package local.filter;

import static local.filter.Core.*;

import android.content.*;
import android.security.keystore.*;
import android.util.Base64;
import com.google.mlkit.genai.common.*;
import com.google.mlkit.genai.prompt.*;
import com.google.mlkit.genai.prompt.java.GenerativeModelFutures;
import java.io.*;
import java.net.*;
import java.security.KeyStore;
import java.util.*;
import java.util.concurrent.*;
import javax.crypto.*;
import javax.crypto.spec.*;
import org.json.*;

final class Models {
  private static GenerativeModelFutures device;
  static final class Temporary extends IOException {
    final long retryMs;
    Temporary(String message,long retryMs){super(message);this.retryMs=retryMs;}
  }

  static String describe(Throwable failure) {
    Throwable cause = failure;
    while (cause.getCause() != null && cause.getCause() != cause) cause = cause.getCause();
    String message = cause.getMessage();
    if (message != null && message.length() > 180) message = message.substring(0, 180);
    return "AICore · " + cause.getClass().getSimpleName() + (message == null ? "" : " · " + message);
  }

  private static synchronized GenerativeModelFutures client(Context c) {
    if (device == null) {
      com.google.mlkit.common.MlKit.initialize(c.getApplicationContext());
      device = GenerativeModelFutures.from(Generation.INSTANCE.getClient());
    }
    return device;
  }

  static String check(Context c, boolean download) throws Exception {
    String status = status(c, download);
    if (!status.equals("Device model ready")) return status;
    try {
      String name = client(c).getBaseModelName().get(5, TimeUnit.SECONDS);
      if (name != null && !name.trim().isEmpty()) status += " · " + name;
    } catch (ExecutionException | TimeoutException ignored) {
      // Some system model versions do not expose a name.
    }
    return status;
  }

  private static String status(Context c, boolean download) throws Exception {
    GenerativeModelFutures d = client(c);
    int state = d.checkStatus().get(25, TimeUnit.SECONDS);
    if (state == FeatureStatus.AVAILABLE) return "Device model ready";
    if (state == FeatureStatus.DOWNLOADING) return "Model download in progress";
    if (state != FeatureStatus.DOWNLOADABLE) return "Device model unavailable";
    if (!download) return "Model download available";
    d.download(
            new DownloadCallback() {
              public void onDownloadStarted(long n) {}

              public void onDownloadProgress(long n) {
                p.edit().putString("device", "Downloaded " + n / 1048576 + " MB").apply();
                refresh(c);
              }

              public void onDownloadCompleted() {}

              public void onDownloadFailed(GenAiException e) {
                error(c, e);
              }
            })
        .get(30, TimeUnit.MINUTES);
    return status(c, false);
  }

  static synchronized String local(Context c, String prompt) throws Exception {
    return local(c, prompt, 512);
  }

  static synchronized String local(Context c, String prompt, int tokens) throws Exception {
    try {
      return generate(c,prompt,tokens);
    } catch (TimeoutException e) {
      throw new IOException("Phone API timed out. Retry with the app open.",e);
    } catch (ExecutionException e) {
      if (backgroundBlocked(e)) throw new IOException("Open Spam Denied and tap Retry. Android paused phone AI in the background.",e);
      if (e.getCause() instanceof GenAiException) {
        int code=((GenAiException)e.getCause()).getErrorCode();
        if(code==GenAiException.ErrorCode.PER_APP_BATTERY_USE_QUOTA_EXCEEDED)
          throw new Temporary("Android paused phone AI for battery usage. Retry later.",300000);
        if(code==GenAiException.ErrorCode.REQUEST_TOO_LARGE)
          throw new IOException("Phone model context is full. Shorten the question or instructions.",e);
      }
      throw new IOException(describe(e),e);
    }
  }

  private static String generate(Context c,String prompt,int tokens) throws Exception {
    String ready = status(c, false);
    if (!ready.equals("Device model ready")) throw new IOException(ready);
    Content.Builder text = new Content.Builder().role(Content.Role.USER);
    text.text(prompt);
    GenerateContentRequest.Builder b =
        new GenerateContentRequest.Builder(Collections.singletonList(text.build()));
    b.setMaxOutputTokens(tokens);
    b.setTemperature(tokens == 16 ? 0.0f : 0.2f);
    Future<GenerateContentResponse> pending=client(c).generateContent(b.build());
    GenerateContentResponse response;
    try { response=pending.get(100,TimeUnit.SECONDS); }
    catch (TimeoutException | InterruptedException e) {
      pending.cancel(true);
      if(e instanceof InterruptedException)Thread.currentThread().interrupt();
      throw e;
    }
    if (response.getCandidates().isEmpty()) throw new IOException("No local answer");
    String reply = response.getCandidates().get(0).getText();
    if (reply == null || reply.trim().isEmpty()) throw new IOException("Empty local answer");
    return reply;
  }

  static SecretKey secret() throws Exception {
    KeyStore ks = KeyStore.getInstance("AndroidKeyStore");
    ks.load(null);
    if (ks.containsAlias("provider")) return (SecretKey) ks.getKey("provider", null);
    KeyGenerator gen = KeyGenerator.getInstance("AES", "AndroidKeyStore");
    gen.init(
        new KeyGenParameterSpec.Builder(
                "provider", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes("GCM")
            .setEncryptionPaddings("NoPadding")
            .build());
    return gen.generateKey();
  }

  static void save(String id, String key) throws Exception {
    Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
    cipher.init(Cipher.ENCRYPT_MODE, secret());
    cipher.updateAAD(id.getBytes("UTF-8"));
    p.edit()
        .putString(
            "key" + id,
            Base64.encodeToString(cipher.getIV(), 2)
                + "."
                + Base64.encodeToString(cipher.doFinal(key.getBytes("UTF-8")), 2))
        .apply();
  }

  static String token(String id) throws Exception {
    String[] v = get("key" + id).split("\\.");
    if (v.length != 2) throw new IOException("Configure a key in Models");
    Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
    cipher.init(Cipher.DECRYPT_MODE, secret(), new GCMParameterSpec(128, Base64.decode(v[0], 2)));
    cipher.updateAAD(id.getBytes("UTF-8"));
    return new String(cipher.doFinal(Base64.decode(v[1], 2)), "UTF-8");
  }

  static final Object connections = new Object();
  static final String[] PROVIDERS = {"Server","OpenAI","Anthropic"};

  static String endpoint(String address) throws Exception {
    URI uri = new URI(address.trim());
    String host = uri.getHost();
    if (host == null || uri.getRawUserInfo()!=null || uri.getRawQuery()!=null
        || uri.getFragment()!=null || uri.getPort()>65535 || uri.getPort()==0)
      throw new IOException("Use a server URL without keys, query parameters or fragments");
    if ("http".equals(uri.getScheme())) {
      if (!host.matches("[0-9]+(\\.[0-9]+){3}")) throw new IOException("Use HTTPS or a private IP address");
      InetAddress ip = InetAddress.getByName(host);
      byte[] octets = ip.getAddress();
      boolean tailnet = octets[0]==100 && (octets[1]&192)==64;
      if (!tailnet && !ip.isSiteLocalAddress() && !ip.isLoopbackAddress())
        throw new IOException("Public endpoints require HTTPS");
    } else if (!"https".equals(uri.getScheme())) throw new IOException("Use HTTP or HTTPS");
    return uri.toASCIIString().replaceAll("/+$","");
  }

  static boolean configured(String id) {
    return Arrays.asList(PROVIDERS).contains(id) && !get("model"+id).isEmpty()
        && (id.equals("Server") ? !get("serverUrl").isEmpty() : !get("key"+id).isEmpty());
  }

  // Android blocks the on-device AICore model while the app is in the background (ErrorCode 30).
  static boolean backgroundBlocked(Throwable e) {
    for (Throwable t = e; t != null; t = t.getCause() == t ? null : t.getCause()) {
      if (t instanceof GenAiException && ((GenAiException) t).getErrorCode() == GenAiException.ErrorCode.BACKGROUND_USE_BLOCKED)
        return true;
      String m = t.getMessage();
      if (m != null && (m.contains("Background usage is blocked") || m.contains("ErrorCode 30"))) return true;
    }
    return false;
  }

  static String connection() {
    String id=get("preferred");
    if (!configured(id) || get("mode").equals("local")) return "";
    return id+" · "+get("model"+id)+(id.equals("Server") ? " · "+get("serverUrl") : "");
  }

  static String autoRoute() {
    String path=get("autoRoute");
    return !path.isEmpty() && !connection().isEmpty() && connection().equals(get("autoConnection"))
        ? path : "";
  }

  static String cloud(String id, String model, boolean responses, String prompt) throws Exception {
    return request(id,model,responses,prompt,false,"");
  }

  static String request(String id, String model, boolean responses, String prompt,
      boolean automatic,String expected) throws Exception {
    return request(id,model,responses,prompt,automatic,expected,false);
  }
  static String request(String id,String model,boolean responses,String prompt,
      boolean automatic,String expected,boolean replies)throws Exception {
    String key, url;
    synchronized (connections) {
      if (!expected.isEmpty() && !expected.equals(connection())) throw new IOException("Connection changed");
      if (get("mode").equals("local") || !configured(id)) throw new IOException("External API disabled");
      url = id.equals("Server") ? endpoint(get("serverUrl")) : "";
      key = id.equals("Server") && get("key"+id).isEmpty() ? "" : token(id);
    }
    if (id.equals("Server")) responses = url.endsWith("/responses");
    JSONObject request = (JSONObject) invoke(
        "provider_request", "provider", id, "model", model, "responses", responses, "prompt", prompt,
        "endpoint",url,"intent",automatic,"replies",replies);
    HttpURLConnection h = (HttpURLConnection) new URL(request.getString("url")).openConnection();
    try {
      h.setConnectTimeout(automatic ? 8000 : 15000);
      h.setReadTimeout(automatic ? 45000 : 90000);
      h.setInstanceFollowRedirects(false);
      h.setRequestMethod("POST");
      h.setDoOutput(true);
      h.setRequestProperty("Content-Type", "application/json");
      if (id.equals("Anthropic")) {
        h.setRequestProperty("anthropic-version", "2023-06-01");
        h.setRequestProperty("x-api-key", key);
      } else if (!key.isEmpty()) h.setRequestProperty("Authorization", "Bearer " + key);
      JSONObject payload = request.getJSONObject("body");
      try (OutputStream out = h.getOutputStream()) {
        out.write(payload.toString().getBytes("UTF-8"));
      }
      if((h.getResponseCode()==400||h.getResponseCode()==422)&&replies&&(payload.has("format")||payload.has("response_format"))){
        h.disconnect();
        return request(id,model,responses,prompt,automatic,expected,false);
      }
      int code=h.getResponseCode();
      if (code != 200) {
        String why;
        if(code==429){
          String retry=h.getHeaderField("Retry-After");
          why=retry!=null && retry.matches("[0-9]{1,6}") ? "Try again in "+retry+" seconds" : "Rate limit or quota reached";
        }else if(code==401 || code==403)why="Check key and model access";
        else if(code>=500)why="Server unavailable. Retry later";
        else why="Check model ID, endpoint and request format";
        String message=id+" / "+model+" HTTP "+code+" - "+why;
        if(code==429 || code==408 || code>=500){
          String retry=h.getHeaderField("Retry-After");
          throw new Temporary(message,retry!=null && retry.matches("[0-9]{1,6}")?Long.parseLong(retry)*1000:0);
        }
        throw new IOException(message);
      }
      StringBuilder result = new StringBuilder();
      try (Reader r = new InputStreamReader(h.getInputStream(), "UTF-8")) {
        char[] buf = new char[4096];
        int n;
        while ((n = r.read(buf)) != -1) {
          if (result.length() > 1048576) throw new IOException("Response too large");
          result.append(buf, 0, n);
        }
      }
      return (String) invoke(
          "provider_answer", "provider", id, "responses", responses,
          "response", new JSONObject(result.toString()));
    } finally {
      h.disconnect();
    }
  }
}
