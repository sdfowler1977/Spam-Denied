package local.filter;

import android.app.*;
import android.content.*;
import android.database.*;
import android.database.sqlite.*;
import android.net.Uri;
import android.provider.ContactsContract;
import android.provider.Telephony;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

class Core {
  static {
    System.loadLibrary("filter");
  }

  static native String call(String json);
  static native String mms(byte[] data);
  static native byte[] mmsEncode(String spec,byte[] data);

  static final String[] cats = {"General", "Promotion", "Notification", "Transaction", "Junk"};
  static final ExecutorService io = Executors.newSingleThreadExecutor();
  static final ExecutorService models = Executors.newFixedThreadPool(2);
  static SQLiteDatabase db;
  static SharedPreferences p;

  static synchronized void init(Context c) {
    if (app == null) app = c.getApplicationContext();
    if (db != null) return;
    p = c.getSharedPreferences("preferences", 0);
    SQLiteDatabase inbox=c.openOrCreateDatabase("inbox",0,null);
    try {
      inbox.enableWriteAheadLogging();
      try (Cursor pr = inbox.rawQuery("PRAGMA cache_size=-8000", null)) { pr.moveToFirst(); }
      try (Cursor pr = inbox.rawQuery("PRAGMA temp_store=MEMORY", null)) { pr.moveToFirst(); }
      JSONObject schema=(JSONObject)invoke("schema","version",inbox.getVersion(),
          "presets",p.getBoolean("areaDefaults",false));
      JSONArray statements=schema.getJSONArray("statements");
      inbox.beginTransaction();
      try {
        for (int i=0;i<statements.length();i++) inbox.execSQL(statements.getString(i));
        if(inbox.getVersion()>0&&inbox.getVersion()<5){
          try(Cursor aliases=inbox.rawQuery("SELECT DISTINCT sender FROM messages WHERE source IN ('SMS','Sent') AND sender IS NOT NULL ORDER BY sender",null)){
            while(aliases.moveToNext()){
              String raw=aliases.getString(0),key=DispatchJob.norm(raw);
              if(!raw.equals(key))inbox.execSQL("UPDATE OR IGNORE messages SET sender=? WHERE sender=? AND source IN ('SMS','Sent')",new Object[]{key,raw});
            }
          }
        }
        if(inbox.getVersion()!=schema.getInt("version"))inbox.setVersion(schema.getInt("version"));
        inbox.setTransactionSuccessful();
      } finally {inbox.endTransaction();}
      db=inbox;
    } catch (Exception e) {
      inbox.close();
      throw new IllegalStateException("Cannot initialize message storage",e);
    }
  }

  static String get(String key) {
    return p.getString(key, "");
  }

  static boolean on(String key) {
    return p.getBoolean(key, false);
  }

  static JSONArray a(Object... o) {
    return new JSONArray(Arrays.asList(o));
  }

  static JSONObject j(Object... o) {
    try {
      JSONObject v = new JSONObject();
      for (int i = 0; i < o.length; i += 2) v.put((String) o[i], o[i + 1]);
      return v;
    } catch (Exception e) {
      throw new IllegalArgumentException(e);
    }
  }

  static JSONArray query(String sql, String... args) {
    JSONArray out = new JSONArray();
    try (Cursor c = db.rawQuery(sql, args)) {
      while (c.moveToNext()) {
        JSONArray row = new JSONArray();
        for (int i = 0; i < c.getColumnCount(); i++)
          if (c.getType(i) == Cursor.FIELD_TYPE_INTEGER) row.put(c.getLong(i));
          else row.put(c.getString(i));
        out.put(row);
      }
    }
    return out;
  }

  static final String MESSAGE_RULES = "kind NOT IN ('Calls','PresetArchive')";

  static JSONArray rules() {
    return query("SELECT kind,value,category FROM rules WHERE enabled=1 AND " + MESSAGE_RULES + " ORDER BY id");
  }

  static JSONArray savedRules() {
    return query("SELECT kind,value,category,enabled FROM rules WHERE " + MESSAGE_RULES + " ORDER BY id");
  }

  static JSONObject filters() throws JSONException {
    return new JSONObject(p.getString("filterOptions", "{}"));
  }

  static Object invoke(String op, Object... fields) throws Exception {
    JSONObject req = j(fields).put("op", op);
    if (op.equals("areas") || op.equals("classify") || op.equals("batch")
        || op.equals("screen") || op.equals("screen_batch")
        || op.equals("preview") || op.equals("samples") || op.equals("audit"))
      req.put("rules", rules()).put("filters", filters()).put("attack", on("attack"));
    JSONObject r = new JSONObject(call(req.toString()));
    if (r.has("error")) throw new IllegalArgumentException(r.getString("error"));
    return r.get("result");
  }

  static void rule(JSONArray r) throws Exception {
    saveRule(r, -1, true);
  }

  static void saveRule(JSONArray r, long original, boolean enabled) throws Exception {
    invoke("validate", "rule", r);
    if ("Calls".equals(r.getString(0))) throw new Exception("Only message rules are supported");
    db.beginTransaction();
    try {
      if (original > 0) {
        if (query("SELECT id FROM rules WHERE kind=? AND value=? AND id<>?",
                r.getString(0), r.getString(1), "" + original).length() > 0)
          throw new Exception("That rule already exists. Edit the saved rule instead.");
        db.execSQL("DELETE FROM rules WHERE id=?", new Object[] {original});
      }
      db.execSQL("INSERT OR REPLACE INTO rules(kind,value,category,enabled) VALUES(?,?,?,?)",
          new Object[] {r.getString(0), r.getString(1), r.getInt(2), enabled ? 1 : 0});
      db.setTransactionSuccessful();
    } finally {
      db.endTransaction();
    }
  }

  static final String cols = "sender,body,category,stamp,source,reason,seen,archived,id";

  static JSONArray row(long id) throws Exception {
    return query("SELECT " + cols + " FROM messages WHERE id=?", String.valueOf(id))
        .getJSONArray(0);
  }

  // The receiver stamps texts with the carrier time; the system inbox uses the arrival time, so one text can carry two stamps.
  static boolean copy(String sender, String body, String src, long stamp) throws Exception {
    try (Cursor c = db.rawQuery("SELECT 1 FROM messages WHERE sender=? AND body=? AND source=? AND abs(stamp-?)<120000 LIMIT 1",
        new String[] {DispatchJob.norm(sender), body, src, String.valueOf(stamp)})) {
      return c.moveToFirst();
    }
  }

  static Context app;
  static final Map<String,Long> threads=new java.util.concurrent.ConcurrentHashMap<>();
  static final String PHONE="[+0-9() .-]{3,}";
  // Android's own conversation for an address: the thread its texts already live in.
  // Only reads the provider, so it never creates an empty conversation in other apps.
  static long threadOf(String address){
    if(app==null||address==null||!address.matches(PHONE)||app.checkSelfPermission("android.permission.READ_SMS")!=0)return 0;
    Long hit=threads.get(address);if(hit!=null)return hit;
    long t=0;
    try(Cursor q=app.getContentResolver().query(Telephony.Sms.CONTENT_URI,new String[]{"thread_id"},
        "PHONE_NUMBERS_EQUAL(address,?)",new String[]{address},"date DESC LIMIT 1")){
      if(q!=null&&q.moveToFirst())t=q.getLong(0);
    }catch(Exception e){return 0;}
    if(t>0){threads.put(address,t);members(t);}
    return t;
  }
  // The thread's recipients as Android records them (the user's own number is never listed).
  static final Set<Long> resolvedThreads=Collections.synchronizedSet(new HashSet<>());
  static void members(long t){
    if(t<=0||app==null||!resolvedThreads.add(t))return;
    if(query("SELECT 1 FROM members WHERE thread=? LIMIT 1",String.valueOf(t)).length()>0)return;
    ContentResolver cr=app.getContentResolver();
    try(Cursor q=cr.query(Uri.parse("content://mms-sms/conversations?simple=true"),new String[]{"recipient_ids"},"_id=?",new String[]{String.valueOf(t)},null)){
      if(q==null||!q.moveToFirst()||q.isNull(0))return;
      for(String id:q.getString(0).trim().split(" +")){
        if(id.isEmpty())continue;
        try(Cursor a=cr.query(Uri.parse("content://mms-sms/canonical-address/"+id),null,null,null,null)){
          if(a==null||!a.moveToFirst())continue;
          String n=a.getString(a.getColumnIndexOrThrow("address"));
          db.execSQL("INSERT OR IGNORE INTO members VALUES(?,?)",new Object[]{t,n.matches(PHONE)?DispatchJob.norm(n):n});
        }
      }
    }catch(Exception e){}
  }
  // Two-way sync of Sender block rules with Android's blocked numbers (open only to the default SMS app).
  // A number both sides had at the last sync and one side has since dropped is unblocked on the other.
  static synchronized JSONObject blockSync(Context c){
    try{
      if(!Delivery.primary(c)||!android.provider.BlockedNumberContract.canCurrentUserBlockNumbers(c))return null;
      ContentResolver cr=c.getContentResolver();Uri list=android.provider.BlockedNumberContract.BlockedNumbers.CONTENT_URI;
      String col=android.provider.BlockedNumberContract.BlockedNumbers.COLUMN_ORIGINAL_NUMBER;
      Map<String,String> sys=new HashMap<>(),mine=new HashMap<>();
      try(Cursor q=cr.query(list,new String[]{col},null,null,null)){
        while(q!=null&&q.moveToNext()){String raw=q.getString(0);if(raw!=null)sys.put(DispatchJob.norm(raw),raw);}
      }
      JSONArray rows=query("SELECT value FROM rules WHERE kind='Sender' AND category=4 AND enabled=1");
      for(int i=0;i<rows.length();i++){String raw=rows.getJSONArray(i).getString(0);mine.put(DispatchJob.norm(raw),raw);}
      Set<String> last=p.getStringSet("blockSync",new HashSet<>()),now=new TreeSet<>(),all=new TreeSet<>(sys.keySet());
      all.addAll(mine.keySet());
      int added=0,blocked=0,removed=0;
      for(String n:all){
        if(!n.matches(PHONE))continue;
        boolean s=sys.containsKey(n),m=mine.containsKey(n);
        if(s&&m)now.add(n);
        else if(s&&last.contains(n)){android.provider.BlockedNumberContract.unblock(c,sys.get(n));removed++;}
        else if(s){saveRule(a("Sender",n,4),-1,true);now.add(n);added++;}
        else if(last.contains(n)){db.execSQL("DELETE FROM rules WHERE kind='Sender' AND category=4 AND value=?",new Object[]{mine.get(n)});removed++;}
        else{ContentValues v=new ContentValues();v.put(col,n);cr.insert(list,v);now.add(n);blocked++;}
      }
      p.edit().putStringSet("blockSync",now).apply();
      return j("added",added,"blocked",blocked,"removed",removed);
    }catch(Exception e){error(c,e);return null;}
  }
  // Older rows learn their Android thread the first time history syncs after an update.
  static void backfill(){
    JSONArray senders=query("SELECT DISTINCT sender FROM messages WHERE thread=0 AND substr(sender,1,1)='+' LIMIT 400");
    for(int i=0;i<senders.length();i++){
      String s=senders.optJSONArray(i).optString(0);
      long t=threadOf(s);
      if(t>0)db.execSQL("UPDATE messages SET thread=? WHERE sender=? AND thread=0",new Object[]{t,s});
    }
  }
  // A chat notification titled with a contact's name joins that contact's SMS conversation.
  static String contactNumber(Context c,String name){
    if(name==null||name.isEmpty()||c.checkSelfPermission("android.permission.READ_CONTACTS")!=0)return null;
    try(Cursor q=c.getContentResolver().query(ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
        new String[]{ContactsContract.CommonDataKinds.Phone.NUMBER},
        ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME+"=?",new String[]{name},null)){
      if(q!=null&&q.moveToFirst())return q.getString(0);
    }catch(Exception e){}
    return null;
  }
  static long insert(
      String sender, String body, long stamp, String src, JSONObject decision, int seen, int arc)
      throws Exception {
    return insert(sender,body,stamp,src,decision,seen,arc,-1);
  }
  static long insert(
      String sender, String body, long stamp, String src, JSONObject decision, int seen, int arc, long thread)
      throws Exception {
    ContentValues v = new ContentValues();
    // MMS from a phone number joins the same conversation as that number's SMS.
    boolean phone = "SMS".equals(src)||"Sent".equals(src)||("MMS".equals(src)&&sender.matches("[+0-9() .-]{7,}"));
    v.put("sender", phone?DispatchJob.norm(sender):sender);
    v.put("body", body);
    v.put("stamp", stamp);
    v.put("source", src);
    v.put("category", decision.getInt("category"));
    v.put("reason", decision.getString("reason"));
    v.put("seen", seen);
    v.put("archived", arc);
    if(thread<0)thread=threadOf(v.getAsString("sender"));
    else members(thread);
    v.put("thread", Math.max(0,thread));
    return db.insertWithOnConflict("messages", null, v, SQLiteDatabase.CONFLICT_IGNORE);
  }

  static void receive(Context c, String sender, String body, long stamp, String src, boolean notify)
      throws Exception {
    receive(c, sender, body, stamp, src, notify, false, -1);
  }

  static void receive(
      Context c,
      String sender,
      String body,
      long stamp,
      String src,
      boolean notify,
      boolean deliver,
      int sub)
      throws Exception {
    if (body == null || body.isEmpty()) return;
    if (sender == null) sender = "Unknown";
    if (src.equals("SMS") && !p.getString("report7726", "").isEmpty()) {
      Object answer = invoke("carrier_followup", "from", sender, "body", body, "pending", p.getString("report7726", ""));
      if (answer instanceof String) {
        p.edit().remove("report7726").apply();
        try { Delivery.sendNow(c, "7726", (String) answer); } catch (Exception e) { error(c, e); }
      }
    }
    JSONObject d;
    boolean sms = src.equals("SMS");
    // Live inbound MMS (WAP push) goes through the same delivery/AI pipeline as SMS once
    // MediaFiles.Received has downloaded it and extracted the attachment text.
    boolean mms = src.equals("MMS") && notify;
    Boolean prior = sms || mms ? Smart.replied(c, sender, stamp, -1) : null;
    try {
      d = sms ? Smart.classify(a(sender, body, "sms"), prior, "")
          : (JSONObject) invoke("classify", "message", a(sender, body, "chat"));
    } catch (Exception e) {
      error(c, e);
      d = j("category", 0, "reason", "Unclassified · see Diagnostics");
    }
    if(sms){
      JSONObject policy=null;
      try{policy=Lists.policy(c,sender,false,Boolean.TRUE.equals(prior));}
      catch(Exception ex){error(c,ex);}
      d=(JSONObject)invoke("inbound","decision",d,"policy",policy,"now",System.currentTimeMillis(),
        "available",ReviewJob.enabled()&&(Smart.allowed("backgroundAI")||Smart.visible));
    }
    int cat=d.getInt("category");
    // A held text waits for a background review only while the phone is awake. With the
    // screen off or in Doze the job could be deferred for a long time, so deliver now.
    android.os.PowerManager pm=c.getSystemService(android.os.PowerManager.class);
    boolean awake=pm==null||(pm.isInteractive()&&!pm.isDeviceIdleMode());
    boolean wait=sms&&d.optBoolean("review")&&awake;
    long id;
    try {
      db.beginTransaction();
      try {
        id = insert(sender, body, stamp, src, d, 0, cat == 4 && on("archive") ? 1 : 0);
        if (sms || mms) Smart.remember(id, prior, d);
        if(sms && id>=0 && notify)db.execSQL("INSERT INTO delivery VALUES(?,?)",new Object[]{id,d.getLong("deadline")});
        // Held until the download finishes (MediaFiles.Received calls finishMessage); the far
        // deadline only lets the delivery job release it if the download never completes.
        if(mms && id>=0){
          db.execSQL("INSERT OR REPLACE INTO delivery VALUES(?,?)",new Object[]{id,System.currentTimeMillis()+600_000L});
        }
        if (deliver && id >= 0) db.execSQL("INSERT INTO local_sms VALUES(?,?)", new Object[] {id, sub});
        db.setTransactionSuccessful();
      } finally {
        db.endTransaction();
      }
    } catch (Exception failure) {
      if (deliver) Delivery.incoming(c, sender, body, stamp, sub);
      throw failure;
    }
    if (id < 0) return;
    // Schedule after committing. Never hold a SQLite writer while acquiring the job lock.
    if(mms)DispatchJob.schedule(c);
    // Automations see every stored message; held texts run after their review in "finish".
    if(!(sms && notify) && !mms){
      final long stored=id;
      DispatchJob.sms.execute(()->{try{DispatchJob.change(c,a("engine",stored));refresh(c);}catch(Exception e){error(c,e);}});
    }
    if(sms && notify){
      if(wait){DispatchJob.schedule(c);Smart.drain(c);}
      else DispatchJob.finishMessage(c,id);
    } else if(notify && !mms) alert(c,id,sender,body,cat,false);
    refresh(c);
  }

  static JSONObject messageSpec(NotificationManager nm,int cat)throws Exception{
    String pref="banner"+cat;
    NotificationChannel legacy=nm.getNotificationChannel("sms"+cat);
    return (JSONObject)invoke("message_channel","category",cat,
        "banner",p.contains(pref)?p.getBoolean(pref,false):JSONObject.NULL,
        "legacyImportance",legacy==null?-1:legacy.getImportance());
  }

  static String messageChannel(NotificationManager nm,int cat)throws Exception{
    JSONObject spec=messageSpec(nm,cat);
    String id=spec.getString("id");
    if(nm.getNotificationChannel(id)==null){
      int importance=spec.getInt("importance");
      NotificationChannel ch=new NotificationChannel(id,spec.getString("name"),importance);
      ch.setLockscreenVisibility(Notification.VISIBILITY_PRIVATE);
      if(importance==NotificationManager.IMPORTANCE_HIGH){
        ch.setSound(android.provider.Settings.System.DEFAULT_NOTIFICATION_URI,
            new android.media.AudioAttributes.Builder()
                .setUsage(android.media.AudioAttributes.USAGE_NOTIFICATION_COMMUNICATION_INSTANT)
                .setContentType(android.media.AudioAttributes.CONTENT_TYPE_SONIFICATION).build());
      }
      nm.createNotificationChannel(ch);
    }
    return id;
  }

  static Notification.Builder messagePreview(Context c,NotificationManager nm,int cat,String title,String body)throws Exception{
    String channel=messageChannel(nm,cat);
    Notification hidden=new Notification.Builder(c,channel)
        .setSmallIcon(android.R.drawable.ic_dialog_email)
        .setContentTitle("New message").setCategory(Notification.CATEGORY_MESSAGE).build();
    return new Notification.Builder(c,channel)
        .setSmallIcon(android.R.drawable.ic_dialog_email)
        .setContentTitle(title).setContentText(body)
        .setStyle(new Notification.BigTextStyle().setBigContentTitle(title).bigText(body))
        .setVisibility(Notification.VISIBILITY_PRIVATE).setPublicVersion(hidden)
        .setCategory(Notification.CATEGORY_MESSAGE).setAutoCancel(true);
  }

  static void alert(Context c,long id,String sender,String body,int cat,boolean threadOn)throws Exception{
    // Received or failed MMS notifies unless its thread is muted, whatever the category alerts say.
    boolean mms=false;
    try(Cursor sq=db.rawQuery("SELECT source FROM messages WHERE id=?",new String[]{Long.toString(id)})){
      mms=sq.moveToFirst()&&"MMS".equals(sq.getString(0));
    }catch(Exception ignored){}
    if (!threadOn && !mms && !p.getBoolean("alert" + cat, cat != 1 && cat != 4)) return;
    try(Cursor mq=db.rawQuery("SELECT muted FROM thread_meta WHERE thread_key=?",new String[]{sender})){
      if(mq.moveToFirst()&&mq.getInt(0)!=0)return;
    }catch(Exception ignored){}
    String displayName=sender;
    try{
      if(c.checkSelfPermission(android.Manifest.permission.READ_CONTACTS)==android.content.pm.PackageManager.PERMISSION_GRANTED){
        try(Cursor cq=c.getContentResolver().query(
            android.net.Uri.withAppendedPath(android.provider.ContactsContract.PhoneLookup.CONTENT_FILTER_URI,android.net.Uri.encode(sender)),
            new String[]{android.provider.ContactsContract.PhoneLookup.DISPLAY_NAME},null,null,null)){
          if(cq!=null&&cq.moveToFirst()&&cq.getString(0)!=null&&!cq.getString(0).isEmpty())displayName=cq.getString(0);
        }
      }
    }catch(Exception ignored){}
    NotificationManager nm = c.getSystemService(NotificationManager.class);
    int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
    int mutFlags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE;
    PendingIntent open =
        PendingIntent.getActivity(
            c, (int) id, new Intent(c, Notice.class).putExtra("row", id), flags);
    Notification.Builder b=messagePreview(c,nm,cat,displayName,body).setContentIntent(open);
    RemoteInput ri = new RemoteInput.Builder("reply_text").setLabel("Reply").build();
    PendingIntent replyPi = PendingIntent.getBroadcast(
        c, (int) id + 100000,
        new Intent(c, Action.class).setAction("Reply").putExtra("row", id).putExtra("sender", sender),
        mutFlags);
    b.addAction(new Notification.Action.Builder((android.graphics.drawable.Icon) null, "Reply", replyPi)
        .addRemoteInput(ri).build());
    for (String name : new String[] {"Read", "Trust"})
      b.addAction(
          new Notification.Action.Builder(
                  (android.graphics.drawable.Icon) null,
                  name,
                  PendingIntent.getBroadcast(
                      c,
                      (int) id,
                      new Intent(c, Action.class).setAction(name).putExtra("row", id),
                      flags))
              .build());
    nm.notify((int) id, b.build());
  }

  static void mark(Context c, long id, boolean read) {
    db.execSQL("UPDATE messages SET seen=? WHERE id=?", new Object[] {read ? 1 : 0, id});
    Context app = c.getApplicationContext();
    io.execute(
        () -> {
          try {
            if (!Delivery.primary(app)) return;
            JSONArray m = row(id);
            if (!m.getString(4).equals("SMS")) return;
            ContentValues change = new ContentValues();
            change.put("read", read ? 1 : 0);
            change.put("seen", read ? 1 : 0);
            app.getContentResolver()
                .update(
                    Telephony.Sms.Inbox.CONTENT_URI,
                    change,
                    "address=? AND date=? AND body=?",
                    new String[] {m.getString(0), m.getString(3), m.getString(1)});
          } catch (Exception ex) {
            error(app, ex);
          }
        });
  }

  static void refresh(Context c) {
    c.sendBroadcast(new Intent("local.filter.UPDATE").setPackage(c.getPackageName()));
  }

  static void error(Context c, Throwable e) {
    p.edit()
        .putString("last", new Date() + " · " + e.getClass().getSimpleName() + " " + e.getMessage())
        .apply();
    refresh(c);
  }

  static JSONObject testRecent(Context c, int limit, String keywords) throws Exception {
    if (limit < 1 || limit > 200) throw new IllegalArgumentException("Choose 1–200 messages");
    JSONArray rows = new JSONArray();
    try (Cursor cursor =
        c.getContentResolver()
            .query(
                Telephony.Sms.Inbox.CONTENT_URI,
                new String[] {"address", "body"},
                null,
                null,
                "date DESC, _id DESC")) {
      if (cursor == null) throw new Exception("SMS inbox unavailable");
      while (rows.length() < limit && cursor.moveToNext()) {
        if (!cursor.isNull(1))
          rows.put(a(cursor.isNull(0) ? "" : cursor.getString(0), cursor.getString(1)));
      }
    }
    return (JSONObject) invoke("audit", "rows", rows, "keywords", keywords);
  }

  static int history(Context c) throws Exception {return history(c,false);}
  static int history(Context c,boolean sync) throws Exception {
    long after=sync?p.getLong("lastImport",0):0;
    long started=System.currentTimeMillis();
    int count = 0;
    try (Cursor cursor =
        c.getContentResolver()
            .query(
                Telephony.Sms.CONTENT_URI,
                new String[] {"address", "body", "date", "read","type","thread_id"},
                "type IN (1,2) AND date>=?",
                new String[]{String.valueOf(after)},
                "date DESC")) {
      if (cursor == null) throw new Exception("SMS inbox unavailable");
      while (!cursor.isAfterLast()) {
        JSONArray batch = new JSONArray();
        while (batch.length() < 256 && cursor.moveToNext())
          batch.put(
              a(
                  cursor.isNull(0) ? "Unknown" : cursor.getString(0),
                  cursor.isNull(1) ? "" : cursor.getString(1),
                  cursor.getLong(2),
                  cursor.getInt(3),cursor.getInt(4)==2?"Sent":"SMS",cursor.getLong(5)));
        if (batch.length() == 0) break;
        JSONArray results = (JSONArray) invoke("batch", "rows", batch);
        db.beginTransaction();
        try {
          for (int i = 0; i < batch.length(); i++) {
            JSONArray m = batch.getJSONArray(i);
            if (copy(m.getString(0), m.getString(1), m.getString(4), m.getLong(2))) continue;
            if (insert(
                    m.getString(0),
                    m.getString(1),
                    m.getLong(2),
                    m.getString(4),
                    "Sent".equals(m.getString(4))? j("category",0,"reason","Sent to network"):results.getJSONObject(i),
                    m.getInt(3),
                    0,
                    m.getLong(5))
                > 0) count++;
          }
          db.setTransactionSuccessful();
        } finally {
          db.endTransaction();
        }
      }
    }
    p.edit().putLong("lastImport",started-60000).apply();
    return count;
  }
}
