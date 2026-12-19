package local.filter;

import static local.filter.Core.*;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.provider.Telephony;
import android.telephony.*;
import java.util.*;
import org.json.*;

public final class Delivery extends BroadcastReceiver {
  // RoleManager is the authority for the SMS role; Telephony's cached default can lag behind it.
  static boolean primary(Context c) {
    android.app.role.RoleManager roles = c.getSystemService(android.app.role.RoleManager.class);
    if (roles != null && roles.isRoleAvailable(android.app.role.RoleManager.ROLE_SMS))
      return roles.isRoleHeld(android.app.role.RoleManager.ROLE_SMS);
    return c.getPackageName().equals(Telephony.Sms.getDefaultSmsPackage(c));
  }

  // Texts that finished while the role check was wrong stayed out of the system inbox; junk stays quarantined.
  static int recoverHeld(Context c) throws Exception {
    if (!primary(c)) return 0;
    org.json.JSONArray rows = Core.query("SELECT m.sender,m.body,m.stamp,l.subscription,m.id FROM local_sms l JOIN messages m ON m.id=l.message_id"
        + " WHERE m.category!=4 AND NOT EXISTS(SELECT 1 FROM delivery d WHERE d.id=l.message_id)");
    for (int i = 0; i < rows.length(); i++) {
      org.json.JSONArray m = rows.getJSONArray(i);
      incoming(c, m.getString(0), m.getString(1), m.getLong(2), m.getInt(3));
      Core.db.execSQL("DELETE FROM local_sms WHERE message_id=?", new Object[] {m.getLong(4)});
    }
    return rows.length();
  }

  static void incoming(Context c, String sender, String body, long time, int sub) {
    ContentValues v = new ContentValues();
    v.put("address", sender);
    v.put("body", body);
    v.put("date", time);
    v.put("date_sent", time);
    v.put("read", 0);
    v.put("seen", 0);
    if (sub >= 0) v.put("sub_id", sub);
    if (c.getContentResolver().insert(Telephony.Sms.Inbox.CONTENT_URI, v) == null)
      throw new IllegalStateException("Unable to save SMS to system inbox");
  }

  static void send(Context c, String number, String body) throws Exception {
    synchronized(DispatchJob.class){DispatchJob.change(c,a("manual",number));sendNow(c,number,body);}
  }
  static void sendNow(Context c,String number,String body)throws Exception{sendNow(c,number,body,p.getInt("defaultSim",-1));}
  static SmsManager smsManager(Context c, int sub) {
    if (sub < 0) sub = p.getInt("defaultSim", -1);
    if (sub < 0) return SmsManager.getDefault();
    if (Build.VERSION.SDK_INT >= 31) return c.getSystemService(SmsManager.class).createForSubscriptionId(sub);
    return SmsManager.getSmsManagerForSubscriptionId(sub);
  }

  // On some phones even divideMessage reads protected SIM group metadata.
  // Skip that lookup for one part. Prefer carrier segmentation for longer texts
  // when available. Never re-send after handing any part to the radio.
  static ArrayList<String> splitSms(SmsManager manager, String body) throws Exception {
    JSONArray chunks = (JSONArray) invoke("sms_parts", "body", body);
    if (chunks.length() > 1) {
      try { return manager.divideMessage(body); }
      catch (RuntimeException denied) {
        if (!(denied instanceof SecurityException) && !String.valueOf(denied.getMessage()).contains("getGroupIdLevel1")) throw denied;
      }
    }
    ArrayList<String> parts = new ArrayList<>();
    for (int i = 0; i < chunks.length(); i++) parts.add(chunks.getString(i));
    return parts;
  }

  // sub chooses the SIM; -1 is the phone's default for texts.
  static void sendNow(Context c,String number,String body,int sub)throws Exception{
    sendNow(c,number,body,sub,null);
  }
  static void sendNow(Context c,String number,String body,int sub,JSONArray auto)throws Exception{
    submitSms(c,number,body,sub,auto,-1);
  }
  static long submitSms(Context c,String number,String body,int sub,JSONArray auto,long retry)throws Exception{
    invoke("compose_check","number",number);
    number=DispatchJob.norm(number);
    boolean owner = primary(c);
    if (number.trim().isEmpty() || body.trim().isEmpty())
      throw new Exception("Enter a number and message");
    SmsManager sm = smsManager(c, sub);
    ArrayList<String> parts = splitSms(sm, body);
    long now = System.currentTimeMillis();
    long id = retry>=0 ? retry : insert(number, body, now, "Sent", j("category", 0, "reason", "Sending"), 1, 0);
    if (id < 0) throw new Exception("Already queued");
    if (retry>=0) claimRetry(id);
    else p.edit().remove("mmsOut:"+id).remove("outbox:"+id).apply();
    p.edit().putLong("smsAttempt:"+id,now).remove("sent:"+id).apply();
    ContentValues record = new ContentValues();
    record.put("address", number);
    record.put("body", body);
    record.put("date", now);
    record.put("read", 1);
    record.put("type", Telephony.Sms.MESSAGE_TYPE_OUTBOX);
    Uri uri = null;
    try {
      // Only the default SMS app writes the provider. Android records texts sent by other apps itself.
      if (owner) {
        String previous=get("outbox:"+id);
        if(retry>=0 && previous.startsWith(Telephony.Sms.CONTENT_URI.toString()+"/")) {
          Uri prior=Uri.parse(previous);
          if(c.getContentResolver().update(prior,record,"address=? AND body=?",new String[]{number,body})>0)uri=prior;
        }
        if(uri==null)uri = c.getContentResolver().insert(Telephony.Sms.CONTENT_URI, record);
        if(uri!=null)p.edit().putString("outbox:"+id,uri.toString()).apply();
        if (uri == null) throw new Exception("System outbox unavailable");
      }
      ArrayList<PendingIntent> callbacks = new ArrayList<>();
      for (int i = 0; i < parts.size(); i++) {
        Intent result =
            new Intent(c, Delivery.class)
                .setData(Uri.parse("localfilter://sent/" + id + "/" + now + "/" + i))
                .putExtra("attemptStamp", now)
                .putExtra("id", id)
                .putExtra("uri", uri == null ? "" : uri.toString())
                .putExtra("count", parts.size());
        if(auto!=null)result.putExtra("autoPhone",number).putExtra("generation",auto.getLong(3))
            .putExtra("attempt",auto.getLong(4)).putExtra("previous",auto.getLong(5));
        callbacks.add(
            PendingIntent.getBroadcast(
                c, 0, result, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_ONE_SHOT));
      }
      ArrayList<PendingIntent> deliveries = null;
      if (p.getBoolean("deliveryReports", false)) {
        deliveries = new ArrayList<>();
        for (int i = 0; i < parts.size(); i++) {
          Intent d = new Intent(c, Delivery.class)
              .setData(Uri.parse("localfilter://delivered/" + id + "/" + now + "/" + i))
                .putExtra("attemptStamp", now)
              .putExtra("id", id)
              .putExtra("delivery", true);
          deliveries.add(PendingIntent.getBroadcast(c, 0, d, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_ONE_SHOT));
        }
      }
      if (parts.size() == 1)
        sm.sendTextMessage(number, null, body, callbacks.get(0), deliveries == null ? null : deliveries.get(0));
      else sm.sendMultipartTextMessage(number, null, parts, callbacks, deliveries);
      return id;
    } catch (Exception e) {
      finish(c, id, uri, false);
      throw e;
    }
  }

  // Picture and group messages: Rust builds the M-Send.req, Android's MMS service sends it.
  static void sendMms(Context c,JSONArray to,String text,long thread)throws Exception{
    sendMms(c,to,text,thread,p.getInt("defaultSim",-1));
  }
  // sub chooses the SIM (the user's selected default SIM unless a scheduled send names one).
  static void sendMms(Context c,JSONArray to,String text,long thread,int sub)throws Exception{
    if(!primary(c))throw new Exception("Choose Spam Denied as the default SMS app to send picture and group messages");
    JSONArray nums=new JSONArray();Set<String> set=new TreeSet<>();
    for(int i=0;i<to.length();i++){
      invoke("compose_check","number",to.getString(i));
      String n=DispatchJob.norm(to.getString(i));if(set.add(n))nums.put(n);
    }
    if(nums.length()==0)throw new Exception("Add a recipient");
    String file=p.getString("attachFile",""),type=p.getString("attachType",""),name=p.getString("attachName","");
    byte[] data=new byte[0];
    if(!file.isEmpty()){
      java.io.File f=MediaFiles.file(c,file);data=new byte[(int)f.length()];
      try(java.io.DataInputStream in=new java.io.DataInputStream(new java.io.FileInputStream(f))){in.readFully(data);}
    }
    long now=System.currentTimeMillis();
    byte[] pdu=mmsEncode(j("to",nums,"text",text,"type",type,"name",name,"id","T"+Long.toHexString(now)).toString(),data);
    if(pdu==null)throw new Exception(text.trim().isEmpty()&&data.length==0?"Type a message or attach a file":"Could not build the MMS");
    try(java.io.FileOutputStream out=new java.io.FileOutputStream(MediaFiles.file(c,now+".send"))){out.write(pdu);}
    if(thread<=0){
      try{thread=Telephony.Threads.getOrCreateThreadId(c,set);}catch(Exception e){thread=0;}
    }
    if(thread>0&&nums.length()>1)for(String n:set)db.execSQL("INSERT OR IGNORE INTO members VALUES(?,?)",new Object[]{thread,n});
    String body=text+(name.isEmpty()?"":(text.isEmpty()?"":"\n")+"\uD83D\uDCCE "+name);
    long id=insert(nums.getString(0),body,now,"Sent",j("category",0,"reason","Sending"),1,0,thread);
    if(id<0)throw new Exception("Already queued");
    p.edit().remove("sent:"+id).remove("mmsOut:"+id).remove("outbox:"+id).remove("smsAttempt:"+id).apply();
    if(!file.isEmpty()){
      String extracted="";
      try{
        JSONObject ex=(JSONObject)invoke("extractDoc","name",name,"mime",type,"data",android.util.Base64.encodeToString(data,android.util.Base64.NO_WRAP));
        if(ex!=null&&ex.optBoolean("ok"))extracted=ex.optString("text","");
      }catch(Exception ignored){}
      db.execSQL("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,?,?,?,?,?)",
        new Object[]{id,name,type,file,extracted,now});
    }
    try{
      Uri saved=writeMmsSent(c,nums,text,name,type,data,thread,now);
      if(saved!=null)p.edit().putString("mmsOut:"+id,saved.toString()).apply();
    }catch(Exception ex){error(c,ex);}
    p.edit().remove("attachFile").remove("attachType").remove("attachName").apply();
    submitMms(c,id,now,sub);
  }

  static void claimRetry(long id)throws Exception{
    ContentValues state=new ContentValues();
    state.put("reason","Sending");
    if(db.update("messages",state,"id=? AND source='Sent' AND (reason='Send failed' OR reason LIKE 'Not sent%')",new String[]{Long.toString(id)})!=1)
      throw new Exception("This message is no longer awaiting retry");
    p.edit().remove("sent:"+id).apply();
  }
  static void retryMms(Context c,long id,long stamp)throws Exception{
    if(!primary(c))throw new Exception("Select Spam Denied as default to retry MMS");
    if(MediaFiles.file(c,stamp+".send").length()==0)throw new Exception("Original MMS unavailable. Your message has been kept.");
    claimRetry(id);
    submitMms(c,id,stamp,p.getInt("defaultSim",-1));
  }
  static void submitMms(Context c,long id,long now,int sub)throws Exception{
    Intent result=new Intent(c,Delivery.class).setData(Uri.parse("localfilter://mms/"+id)).putExtra("id",id).putExtra("uri","").putExtra("count",1);
    try{
      smsManager(c,sub).sendMultimediaMessage(c,MediaFiles.uri(c,now+".send"),null,null,
        PendingIntent.getBroadcast(c,0,result,PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_ONE_SHOT));
    }catch(Exception e){finish(c,id,null,false);throw e;}
    refresh(c);
  }

  // Persist outgoing MMS into Android's content://mms so other SMS apps see sent MMS too.
  static Uri writeMmsSent(Context c, JSONArray nums, String text, String name, String type, byte[] data, long thread, long now) {
    if (!primary(c)) return null;
    ContentValues mms = new ContentValues();
    mms.put("thread_id", thread);
    mms.put("date", now / 1000);
    mms.put("msg_box", 4); // Outbox until the carrier callback
    mms.put("read", 1);
    mms.put("seen", 1);
    mms.put("m_type", 128); // M-Send.req
    mms.put("v", 18);
    mms.put("ct_t", "application/vnd.wap.multipart.related");
    Uri msgUri = c.getContentResolver().insert(Telephony.Mms.Outbox.CONTENT_URI, mms);
    if (msgUri == null) return null;
    long mid = ContentUris.parseId(msgUri);
    for (int i = 0; i < nums.length(); i++) {
      ContentValues addr = new ContentValues();
      addr.put("address", nums.optString(i));
      addr.put("type", 151); // PduHeaders.TO
      addr.put("charset", 106);
      c.getContentResolver().insert(Uri.parse("content://mms/" + mid + "/addr"), addr);
    }
    if (text != null && !text.isEmpty()) {
      ContentValues tp = new ContentValues();
      tp.put("ct", "text/plain");
      tp.put("chset", 106);
      tp.put("text", text);
      c.getContentResolver().insert(Uri.parse("content://mms/" + mid + "/part"), tp);
    }
    if (data != null && data.length > 0) {
      ContentValues bp = new ContentValues();
      bp.put("ct", type == null || type.isEmpty() ? "application/octet-stream" : type);
      bp.put("name", name == null || name.isEmpty() ? "attachment" : name);
      bp.put("fn", name == null || name.isEmpty() ? "attachment" : name);
      Uri partUri = c.getContentResolver().insert(Uri.parse("content://mms/" + mid + "/part"), bp);
      if (partUri != null) {
        try (java.io.OutputStream out = c.getContentResolver().openOutputStream(partUri)) {
          if (out != null) out.write(data);
        } catch (Exception ignored) {}
      }
    }
    return ContentUris.withAppendedId(Telephony.Mms.CONTENT_URI,mid);
  }

  static void finish(Context c, long id, Uri uri, boolean ok) {
    db.execSQL(
        "UPDATE messages SET reason=? WHERE id=?",
        new Object[] {ok ? "Sent to network" : "Send failed", id});
    ContentValues cv = new ContentValues();
    cv.put("type", ok ? Telephony.Sms.MESSAGE_TYPE_SENT : Telephony.Sms.MESSAGE_TYPE_FAILED);
    try{
      if (uri != null) c.getContentResolver().update(uri, cv, null, null);
      String saved=get("mmsOut:"+id);
      if(saved.startsWith("content://mms/")){
        ContentValues box=new ContentValues();
        box.put("msg_box",ok?2:5);
        c.getContentResolver().update(Uri.parse(saved),box,null,null);
      }
    }catch(Exception e){error(c,e);}
    if(ok)p.edit().remove("outbox:"+id).remove("mmsOut:"+id).apply();
    refresh(c);
  }

  public void onReceive(Context c, Intent data) {
    init(c);
    long id = data.getLongExtra("id", -1);
    if(data.hasExtra("attemptStamp") && data.getLongExtra("attemptStamp",0)!=p.getLong("smsAttempt:"+id,-1))return;
    if (data.getBooleanExtra("delivery", false)) {
      if (getResultCode() == Activity.RESULT_OK && id > 0) {
        db.execSQL("UPDATE messages SET delivered=1 WHERE id=?", new Object[]{id});
        refresh(c);
      }
      return;
    }
    String key = "sent:" + id;
    try {
      int n = p.getInt(key, 0);
      if (n < 0) return;
      boolean ok = getResultCode() == Activity.RESULT_OK;
      if (!ok || n + 1 >= data.getIntExtra("count", 1)) {
        p.edit().putInt(key, -1).apply();
        String uri = data.getStringExtra("uri");
        finish(c, id, uri == null || uri.isEmpty() ? null : Uri.parse(uri), ok);
        if(data.hasExtra("autoPhone"))
          DispatchJob.change(c,a("smsResult",data.getStringExtra("autoPhone"),data.getLongExtra("generation",-1),
              data.getLongExtra("attempt",-1),data.getLongExtra("previous",0),ok,getResultCode()));
      } else p.edit().putInt(key, n + 1).apply();
    } catch (Exception e) {
      error(c, e);
    }
  }

  public static final class Quick extends Service {
    public IBinder onBind(Intent in) {
      return null;
    }

    public int onStartCommand(Intent in, int flags, int id) {
      try {
        init(this);
        if ("android.intent.action.RESPOND_VIA_MESSAGE".equals(in.getAction()))
          send(this, in.getData().getSchemeSpecificPart(), in.getStringExtra(Intent.EXTRA_TEXT));
      } catch (Exception e) {
        error(this, e);
      } finally {
        stopSelf(id);
      }
      return START_NOT_STICKY;
    }
  }

  public static final class Media extends BroadcastReceiver {
    public void onReceive(Context c, Intent in) {
      if (!Telephony.Sms.Intents.WAP_PUSH_DELIVER_ACTION.equals(in.getAction())) return;
      final PendingResult done = goAsync();
      final PowerManager.WakeLock awake = DispatchJob.hold(c.getApplicationContext());
      final Context app = c.getApplicationContext();
      io.execute(() -> {
        try { media(app, in); }
        finally { DispatchJob.release(awake); done.finish(); }
      });
    }
    static void media(Context c, Intent in) {
      init(c);
      try {
        byte[] pdu = in.getByteArrayExtra("data");
        if (pdu == null) return;
        long t = System.currentTimeMillis();
        db.execSQL(
            "CREATE TABLE IF NOT EXISTS media(stamp INTEGER PRIMARY KEY,pdu BLOB,subscription"
                + " INTEGER)");
        db.execSQL(
            "INSERT INTO media VALUES(?,?,?)",
            new Object[] {t, pdu, in.getIntExtra("subscription", -1)});
        String from = "Carrier";
        try {
          String parsed = mms(pdu);
          if (parsed != null && !"null".equals(parsed)) {
            String f = new JSONObject(parsed).optString("from", "");
            if (!f.isEmpty()) from = DispatchJob.norm(f);
          }
        } catch (Exception ignored) {}
        receive(c, from, "Multimedia message downloading…", t, "MMS", true);
        if (primary(c)) {
          final long ts = t;
          io.execute(() -> { try { MediaFiles.retrieve(c, ts); } catch (Exception ignored) {} });
        }
      } catch (Exception e) {
        error(c, e);
      }
    }
  }
}
