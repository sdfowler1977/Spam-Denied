package local.filter;

import static local.filter.Core.*;

import android.app.*;
import android.app.role.RoleManager;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.database.Cursor;
import android.os.Build;
import android.provider.*;
import java.util.*;
import org.json.*;

// Android platform operations called by the native controller. No network input
// or exported intent is accepted as a controller action.
final class Platform {
  static final java.util.concurrent.ConcurrentHashMap<String,String> nameCache=new java.util.concurrent.ConcurrentHashMap<>();
  static volatile long nameCacheAt=0;
  // Display names for conversation addresses, cached in memory to avoid UI-thread Binder IPC storms.
  static JSONObject names(Context c,JSONArray numbers){
    JSONObject out=j();
    if(c.checkSelfPermission("android.permission.READ_CONTACTS")!=0)return out;
    long now=System.currentTimeMillis();
    if(now-nameCacheAt>300_000L){nameCache.clear();nameCacheAt=now;}
    for(int i=0;i<numbers.length();i++){
      String n=numbers.optString(i);
      if(n.isEmpty()||out.has(n))continue;
      String cached=nameCache.get(n);
      if(cached!=null){
        if(!cached.isEmpty())try{out.put(n,cached);}catch(Exception ignored){}
        continue;
      }
      String found="";
      try(Cursor cur=c.getContentResolver().query(Uri.withAppendedPath(ContactsContract.PhoneLookup.CONTENT_FILTER_URI,Uri.encode(n)),new String[]{ContactsContract.PhoneLookup.DISPLAY_NAME},null,null,null)){
        if(cur!=null&&cur.moveToFirst()){
          String v=cur.getString(0);
          if(v!=null)found=v;
        }
      }catch(Exception e){}
      nameCache.put(n,found);
      if(!found.isEmpty())try{out.put(n,found);}catch(Exception ignored){}
    }
    return out;
  }
  // Normalized numbers of contacts whose name matches a search.
  static JSONArray contactSearch(Context c,String q){
    JSONArray out=new JSONArray();
    if(q.trim().isEmpty()||c.checkSelfPermission("android.permission.READ_CONTACTS")!=0)return out;
    try(Cursor cur=c.getContentResolver().query(Uri.withAppendedPath(ContactsContract.CommonDataKinds.Phone.CONTENT_FILTER_URI,Uri.encode(q.trim())),new String[]{ContactsContract.CommonDataKinds.Phone.NUMBER},null,null,null)){
      while(cur!=null&&cur.moveToNext()&&out.length()<200){
        try{out.put(DispatchJob.norm(cur.getString(0)));}catch(Exception e){}
      }
    }catch(Exception e){}
    return out;
  }
  // Every phone contact as [name, number], for the AI replies by contact list.
  static JSONArray contactAll(Context c){
    JSONArray out=new JSONArray();
    if(c.checkSelfPermission("android.permission.READ_CONTACTS")!=0)return out;
    try(Cursor cur=c.getContentResolver().query(ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
        new String[]{ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME,ContactsContract.CommonDataKinds.Phone.NUMBER},null,null,null)){
      while(cur!=null&&cur.moveToNext()&&out.length()<20000){
        String num=cur.getString(1);
        if(num==null||num.trim().isEmpty())continue;
        JSONArray row=new JSONArray();
        row.put(cur.getString(0)==null?"":cur.getString(0));row.put(num);out.put(row);
      }
    }catch(Exception e){}
    return out;
  }
  static JSONObject snapshot(Panel c) throws Exception {
    Calendar date=Calendar.getInstance();
    date.set(Calendar.HOUR_OF_DAY,0);date.set(Calendar.MINUTE,0);date.set(Calendar.SECOND,0);
    date.set(Calendar.MILLISECOND,0);
    JSONObject configured=j(),stored=j();
    JSONObject out=j("filters",filters(),"configured",configured,"stored",stored,
        "contactsReadable",c.granted("READ_CONTACTS"),"receive",c.granted("RECEIVE_SMS"),"read",c.granted("READ_SMS"),"send",c.granted("SEND_SMS"),
        "listening",c.listening(),"alerts",c.getSystemService(NotificationManager.class).areNotificationsEnabled(),
        "primary",Delivery.primary(c),"mms",MmsText.enabled(c),"connection",Models.connection(),
        "route",Models.autoRoute(),"abi",Build.SUPPORTED_ABIS[0],"cpu",Runtime.getRuntime().availableProcessors(),
        "midnight",date.getTimeInMillis(),"height",c.getResources().getConfiguration().screenHeightDp);
    date.add(Calendar.DATE,-1);out.put("yesterday",date.getTimeInMillis());
    for(String id:Models.PROVIDERS){
      configured.put(id,Models.configured(id));stored.put(id,!get("key"+id).isEmpty());
      out.put("model"+id,get("model"+id));
    }
    for(String key:new String[]{"mode","source","device","last","serverUrl","preferred","swipeLeft","swipeRight"})out.put(key,get(key));
    // Stored switches never shadow live status such as primary, send or read.
    for(Map.Entry<String,?> e:p.getAll().entrySet())if(e.getValue() instanceof Boolean&&!out.has(e.getKey()))out.put(e.getKey(),e.getValue());
    out.put("waiting",android.database.DatabaseUtils.longForQuery(db,"SELECT count(*) FROM delivery",null));
    out.put("screening",c.getSystemService(RoleManager.class).isRoleHeld(RoleManager.ROLE_CALL_SCREENING));
    out.put("lastCall",get("lastCall"));
    out.put("battery",c.getSystemService(android.os.PowerManager.class).isIgnoringBatteryOptimizations(c.getPackageName()));
    out.put("misses",p.getInt("misses",0));
    out.put("aiMaxReplies",p.getInt("aiMaxReplies",3));
    out.put("aiCooldownSec",p.getInt("aiCooldownSec",60));
    out.put("aiInstructions",get("aiInstructions"));
    out.put("aiLearnTone",p.getBoolean("aiLearnTone",true));
    out.put("aiTone",get("aiTone"));
    out.put("themeBrightness",p.getInt("themeBrightness",8));
    out.put("themeBg",p.getInt("themeBg",0));
    out.put("themeOut",p.getInt("themeOut",0xff7c4dff));
    out.put("themeIn",p.getInt("themeIn",0xff2b2d31));
    out.put("themeAccent",p.getInt("themeAccent",0xff6ddbf0));
    out.put("attachName",get("attachName"));
    JSONArray simsArr=new JSONArray();
    try{
      android.telephony.SubscriptionManager sm=c.getSystemService(android.telephony.SubscriptionManager.class);
      if(sm!=null){
        java.util.List<android.telephony.SubscriptionInfo> list=sm.getActiveSubscriptionInfoList();
        if(list!=null)for(android.telephony.SubscriptionInfo si:list){
          simsArr.put(j("id",si.getSubscriptionId(),"name",String.valueOf(si.getDisplayName())));
        }
      }
    }catch(Exception ignored){}
    out.put("sims",simsArr);
    out.put("backgroundReply",Models.connection().equals(get("backgroundReply"))?Models.connection():"");
    out.put("defaultSim",p.getInt("defaultSim",-1));
    out.put("engine",new JSONObject(p.getString("engine","{}")));
    out.put("now",System.currentTimeMillis());
    out.put("zone",TimeZone.getDefault().getOffset(System.currentTimeMillis())/60000);
    AlarmManager am=c.getSystemService(AlarmManager.class);
    out.put("exactAlarms",Build.VERSION.SDK_INT<31 || (am!=null&&am.canScheduleExactAlarms()));
    String undo=get("setupUndo");
    out.put("setupUndo",undo.startsWith("[")?new JSONArray(undo):new JSONArray());
    return out;
  }

  static void save(JSONObject patch) throws Exception {
    SharedPreferences.Editor edit=p.edit();
    for(Iterator<String> keys=patch.keys();keys.hasNext();){
      String k=keys.next();
      Object value=patch.get(k);
      if(k.equals("filters"))edit.putString("filterOptions",value.toString());
      else if(value instanceof Boolean)edit.putBoolean(k,(Boolean)value);
      else if(value instanceof Number)edit.putInt(k,((Number)value).intValue());
      else edit.putString(k,value.toString());
    }
    edit.apply();
  }

  static void clearRoute(){
    p.edit().remove("autoRoute").remove("autoConnection").remove("routeId").apply();
  }

  static void connection(JSONArray r)throws Exception{
    synchronized(Models.connections){
      String id=r.getString(1);
      SharedPreferences.Editor edit=p.edit();
      if(r.length()==2){
        edit.remove("key"+id).remove("model"+id);
        if(id.equals("Server"))edit.remove("serverUrl");
        if(id.equals(get("preferred")))edit.remove("preferred");
      }else{
        if(!r.getString(3).isEmpty())Models.save(id,r.getString(3));
        edit.putString("model"+id,r.getString(2)).putString("preferred",id);
        if(id.equals("Server"))edit.putString("serverUrl",r.getString(4));
        if(id.equals("OpenAI"))edit.putBoolean("responses",r.getBoolean(5));
      }
      edit.apply();
      if(!Models.connection().equals(get("autoConnection")))clearRoute();
      if(!Models.connection().equals(get("backgroundReply")))p.edit().remove("backgroundReply").apply();
    }
  }

  // Read aloud with the phone's own text-to-speech engine.
  static android.speech.tts.TextToSpeech tts;static boolean ttsReady;static String ttsPending;
  static void speak(Context c,String text){
    if(tts!=null&&ttsReady){tts.speak(text,android.speech.tts.TextToSpeech.QUEUE_FLUSH,null,"msg");return;}
    ttsPending=text;
    if(tts==null)tts=new android.speech.tts.TextToSpeech(c.getApplicationContext(),st->{
      ttsReady=st==android.speech.tts.TextToSpeech.SUCCESS;
      if(ttsReady&&ttsPending!=null)tts.speak(ttsPending,android.speech.tts.TextToSpeech.QUEUE_FLUSH,null,"msg");
      ttsPending=null;
    });
  }
  static Object call(Panel c,JSONArray r)throws Exception{
    String cmd=r.getString(0);
    switch(cmd){
      case "query": case "exec":{
        JSONArray params=r.getJSONArray(2);
        String[] args=new String[params.length()];
        for(int i=0;i<args.length;i++)args[i]=params.getString(i);
        if(cmd.equals("query"))return query(r.getString(1),args);
        db.execSQL(r.getString(1),args);break;
      }
      case "screenRole":{
        RoleManager m=c.getSystemService(RoleManager.class);
        if(!m.isRoleAvailable(RoleManager.ROLE_CALL_SCREENING))throw new Exception("Call screening unavailable");
        if(m.isRoleHeld(RoleManager.ROLE_CALL_SCREENING))c.startActivity(new Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS));
        else c.startActivityForResult(m.createRequestRoleIntent(RoleManager.ROLE_CALL_SCREENING),44);
        break;
      }
      case "contacts":{
        Intent pick=new Intent(Intent.ACTION_PICK,ContactsContract.CommonDataKinds.Phone.CONTENT_URI);
        c.startActivityForResult(pick,42);break;
      }
      case "digestSchedule":p.edit().putBoolean("dailyDigest",r.getBoolean(1)).apply();DispatchJob.digestAt(c);break;
      case "takeOver":case "agentRead":case "agentWrite":return DispatchJob.change(c,r);
      case "names":return names(c,r.getJSONArray(1));
      case "aiStatus":return get("ai:"+DispatchJob.norm(r.getString(1)));
      case "replyNow":return DispatchJob.change(c,r);
      case "exactAccess":
        if(Build.VERSION.SDK_INT>=31)c.startActivity(new Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM,Uri.parse("package:"+c.getPackageName())));
        break;
      case "battery":
        c.startActivity(new Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,Uri.parse("package:"+c.getPackageName())));break;
      case "contactSearch":return contactSearch(c,r.getString(1));
      case "contactAll":return contactAll(c);
      case "generate":{
        String raw=DispatchJob.model(c,(JSONArray)DispatchJob.change(c,r));
        return invoke("reply_options","answer",raw);
      }
      case "copilotReply":{
        String prompt=r.getString(2);
        String route=r.optString(3,"");
        return DispatchJob.model(c,a(route,prompt,false));
      }
      case "resolve":DispatchJob.finishMessage(c,r.getLong(1));break;
      case "feedLoad":return Lists.load(c,r.getString(1));
      case "feedRemove":Lists.remove(c,r.getString(1));break;
      case "reputation":return Lists.lookup(r.getString(1),r.getString(2),r.getString(3),r.getString(4));
      case "carrierInbox":{
        JSONArray list=query("SELECT stamp FROM media ORDER BY stamp DESC LIMIT 100");
        for(int i=0;i<list.length();i++){
          JSONArray row=list.getJSONArray(i);
          row.put(get("mms"+row.getLong(0)));
        }
        return list;
      }
      case "retrieve":MediaFiles.retrieve(c,r.getLong(1));break;
      case "carrierParts":{
        JSONArray list=MediaFiles.parts(c,r.getLong(1));
        for(int i=0;i<list.length();i++)list.getJSONArray(i).put(get("transcript:carrier:"+r.getLong(1)+"."+i));
        return list;
      }
      case "carrierView":{
        Uri part=MediaFiles.uri(c,r.getLong(1)+"."+r.getInt(2));
        Intent view=new Intent(Intent.ACTION_VIEW).setDataAndType(part,r.getString(3)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        c.startActivity(Intent.createChooser(view,"Open attachment"));break;
      }
      case "parts":{
        JSONArray list=new JSONArray();
        try(Cursor parts=c.getContentResolver().query(Uri.parse("content://mms/part"),new String[]{"_id","ct","name","cl"},"_data IS NOT NULL",null,"_id DESC")){
          if(parts!=null)while(parts.moveToNext()&&list.length()<150){
            String mime=parts.getString(1);
            if(mime==null||!(mime.startsWith("image/")||mime.startsWith("video/")||mime.startsWith("audio/")||mime.equals("application/pdf")||mime.equals("text/x-vcard")))continue;
            list.put(a(parts.getLong(0),mime,parts.isNull(2)?parts.isNull(3)?"Attachment":parts.getString(3):parts.getString(2),get("transcript:part"+parts.getLong(0))));
          }
        }return list;
      }
      case "showPart":{
        Uri part=ContentUris.withAppendedId(Uri.parse("content://mms/part"),r.getLong(1));
        Intent view=new Intent(Intent.ACTION_VIEW).setDataAndType(part,r.getString(2)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        c.startActivity(Intent.createChooser(view,"Open attachment"));break;
      }
      case "row":return row(r.getLong(1));
      case "rules":return rules();
      case "ideas":return get("ideas");
      case "save":save(r.getJSONObject(1));break;
      case "mark":{
        long id=r.getLong(1);
        mark(c,id,r.getBoolean(2));
        if(r.getBoolean(2))c.getSystemService(NotificationManager.class).cancel((int)id);
        break;
      }
      case "correct":{
        db.beginTransaction();
        try{
          JSONArray learn=r.getJSONArray(3);
          if(!learn.getString(1).isEmpty())rule(learn);
          db.execSQL("UPDATE messages SET category=?,reason='Your correction',archived=0 WHERE id=?",
              new Object[]{r.getInt(2),r.getLong(1)});
          db.execSQL("UPDATE decisions SET pending=0 WHERE message_id=?",new Object[]{r.getLong(1)});
          db.setTransactionSuccessful();
        }finally{db.endTransaction();}
        break;
      }
      case "saveRule":saveRule(r.getJSONArray(1),r.getLong(2),true);break;
      case "begin":db.beginTransaction();break;
      case "finish":
        try{if(r.getBoolean(1))db.setTransactionSuccessful();}
        finally{db.endTransaction();}
        break;
      case "updateRows":{
        JSONArray rows=r.getJSONArray(2);
        for(int i=0;i<rows.length();i++){
          JSONArray row=rows.getJSONArray(i);
          db.execSQL(r.getString(1),new Object[]{row.getInt(0),row.getString(1),row.getLong(2)});
        }
        break;
      }
      case "history":return history(c);
      case "audit":return testRecent(c,r.getInt(1),r.getString(2));
      case "monitor":MmsText.set(c,r.getBoolean(1));break;
      case "readText":{
        JSONArray sample=r.optJSONArray(2);
        JSONArray msg=sample==null?MmsText.latest(c,r.getBoolean(1)):sample;
        Boolean history=msg!=null&&msg.length()>5?
            Smart.replied(c,msg.getString(0),msg.getLong(3),msg.getLong(5)):null;
        return a(msg,history);
      }
      case "predict":return Smart.predict(c,r.getString(1),r.isNull(2)?null:r.getBoolean(2));
      case "jobStatus":return ReviewJob.state(c);
      case "reschedule":ReviewJob.scheduleIfNeeded(c);Smart.drain(c);break;
      case "drain":Smart.drain(c);break;
      case "probe":
        if(r.getString(1).equals("here"))ReviewJob.foregroundTest(c,r.getBoolean(2));
        else ReviewJob.test(c,r.getString(1),r.getBoolean(2));
        break;
      case "clearRoute":clearRoute();break;
      case "route":
        synchronized(Models.connections){
          if(!r.getString(2).equals(Models.connection()))throw new Exception("Connection changed");
          p.edit().putString("autoRoute",r.getString(1)).putString("autoConnection",r.getString(2))
              .putString("routeId",UUID.randomUUID().toString()).apply();
        }break;
      case "endpoint":return Models.endpoint(r.getString(1));
      case "connection":connection(r);break;
      case "check":
        try{return Models.check(c,r.getBoolean(1));}catch(Exception e){return Models.describe(e);}
      case "local":return Models.local(c,r.getString(1));
      case "copy":{
        ClipboardManager cb=c.getSystemService(ClipboardManager.class);
        cb.setPrimaryClip(ClipData.newPlainText("Message",r.getString(1)));break;
      }
      case "speak":speak(c,r.getString(1));break;
      case "listen":c.listen();break;
      case "attach":c.attach();break;
      case "pickText":c.pickText(r.getString(1));break;
      case "pickDoc":c.pickDoc(r.getString(1));break;
      case "saveText":c.saveText(r.getString(1),r.getString(2));break;
      case "attachAny":c.attachAny();break;
      case "recordVoice":c.recordVoice();break;
      case "pickContact":c.pickContactForChat();break;
      case "openAttachment":c.openAttachment(r.getString(1),r.getString(2));break;
      case "playAudio":c.playAudio(r.getString(1));break;
      case "openMaps":{
        Uri geo=Uri.parse("geo:0,0?q="+Uri.encode(r.getString(1)));
        Intent mi=new Intent(Intent.ACTION_VIEW,geo);
        try{c.startActivity(mi);}catch(Exception e){c.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse("https://maps.google.com/?q="+Uri.encode(r.getString(1)))));}
        break;}
      case "openCalendarInsert":CalendarBridge.openInsert(c,r.optString(1,""),r.optLong(2,0),r.optLong(3,0),r.optString(4,""));break;
      case "openUrl":c.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(r.getString(1))));break;
      case "openEmail":c.startActivity(new Intent(Intent.ACTION_SENDTO,Uri.parse("mailto:"+r.getString(1))));break;
      case "openDial":c.startActivity(new Intent(Intent.ACTION_DIAL,Uri.parse("tel:"+r.getString(1))));break;
      case "calendarList":return CalendarBridge.list(c,r.optLong(1,0),r.optLong(2,0));
      case "calendarFreeBusy":return CalendarBridge.freeBusy(c,r.optLong(1,0),r.optLong(2,0));
      case "calendarCanWrite":return CalendarBridge.canWrite(c);
      case "calendarCreate":return CalendarBridge.create(c,r.getString(1),r.optLong(2,0),r.optLong(3,0),r.optString(4,""),r.optString(5,""));
      case "engineTimer":DispatchJob.engineAt(c,r.getLong(1));break;
      case "transcribe":{
        String key=r.getString(1);
        Uri audio=key.startsWith("part")?ContentUris.withAppendedId(Uri.parse("content://mms/part"),Long.parseLong(key.substring(4))):MediaFiles.uri(c,key.substring(8));
        Transcribe.run(c,audio,key);break;
      }
      case "blockSync":{JSONObject done=blockSync(c);return done==null?JSONObject.NULL:done;}
      case "dropAttachment":p.edit().remove("attachFile").remove("attachType").remove("attachName").apply();break;
      case "retryMms":Delivery.retryMms(c,r.getLong(1),r.getLong(2));break;
      case "retrySms":
        synchronized(DispatchJob.class){
          DispatchJob.change(c,a("manual",r.getString(2)));
          Delivery.submitSms(c,r.getString(2),r.getString(3),p.getInt("defaultSim",-1),null,r.getLong(1));
        }
        break;
      case "sendMms":Delivery.sendMms(c,r.getJSONArray(1),r.getString(2),r.getLong(3));break;
      case "setupModel":return DispatchJob.model(c,new JSONArray().put(Models.connection()).put(r.getString(1)).put(false));
      case "remote":{
        String id=r.getString(1),model=r.getString(2);
        synchronized(Models.connections){
          if(!model.equals(get("model"+id))||id.equals("Server")&&!r.getString(5).equals(get("serverUrl")))
            throw new Exception("Connection changed. Preview it again.");
        }
        return Models.cloud(id,model,r.getBoolean(3),r.getString(4));
      }
      case "permission":
        c.requestPermissions(new String[]{"android.permission."+r.getString(1)},r.getInt(2));break;
      case "permissionCalendar":
        c.permissionCalendar();break;
      case "applyTheme":c.applyTheme();break;
      case "pickAvatar":c.pickAvatar(r.getString(1));break;
      case "clearAvatar":c.clearAvatar(r.getString(1));break;
      case "messageChannels":{
        NotificationManager nm=c.getSystemService(NotificationManager.class);
        JSONArray channels=a();
        for(int index=0;index<cats.length;index++){
          NotificationChannel ch=nm.getNotificationChannel(messageSpec(nm,index).getString("id"));
          channels.put(ch==null?j():j("importance",ch.getImportance()));
        }
        int mode=nm.getCurrentInterruptionFilter();
        return j("enabled",nm.areNotificationsEnabled(),"channels",channels,
            "paused",mode!=NotificationManager.INTERRUPTION_FILTER_ALL&&mode!=NotificationManager.INTERRUPTION_FILTER_UNKNOWN);
      }
      case "openMessageChannel":{
        String id=messageChannel(c.getSystemService(NotificationManager.class),r.getInt(1));
        Intent settings=new Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
            .putExtra(Settings.EXTRA_APP_PACKAGE,c.getPackageName()).putExtra(Settings.EXTRA_CHANNEL_ID,id);
        try{c.startActivity(settings);}
        catch(ActivityNotFoundException e){c.startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(Settings.EXTRA_APP_PACKAGE,c.getPackageName()));}
        break;
      }
      case "sampleNotification":{
        NotificationManager nm=c.getSystemService(NotificationManager.class);
        nm.notify("messagePreview",1,messagePreview(c,nm,r.getInt(1),r.getString(2),r.getString(3))
            .setTimeoutAfter(60000).build());
        break;
      }
      case "notification":
        if(Build.VERSION.SDK_INT>=33&&!c.granted("POST_NOTIFICATIONS"))
          c.requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"},12);
        else c.startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(Settings.EXTRA_APP_PACKAGE,c.getPackageName()));
        break;
      case "permissions":c.startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
          Uri.parse("package:"+c.getPackageName())));break;
      case "listener":c.startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS));break;
      case "defaultApps":c.startActivity(new Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS));break;
      case "requestRole":{
        RoleManager rm=c.getSystemService(RoleManager.class);
        if(!rm.isRoleAvailable(RoleManager.ROLE_SMS))throw new Exception("No SMS role on this device");
        c.startActivityForResult(rm.createRequestRoleIntent(RoleManager.ROLE_SMS),21);
        break;
      }
      case "document":c.pw=r.getString(2);c.document(r.getInt(1));break;
      case "apps":{
        Set<String> seen=new HashSet<>();
        JSONArray apps=a();
        PackageManager pm=c.getPackageManager();
        List<ResolveInfo> choices=pm.queryIntentActivities(new Intent(Intent.ACTION_MAIN)
            .addCategory(Intent.CATEGORY_LAUNCHER),0);
        choices.sort(new ResolveInfo.DisplayNameComparator(pm));
        String sms=Telephony.Sms.getDefaultSmsPackage(c);
        for(ResolveInfo info:choices){
          String pkg=info.activityInfo.packageName;
          if(seen.add(pkg)&&!pkg.equals(c.getPackageName())&&!pkg.equals(sms))
            apps.put(a(pkg,info.loadLabel(pm).toString()));
        }
        for(String pkg:p.getStringSet("chatApps",new TreeSet<>())){
          if(!seen.add(pkg)||pkg.equals(sms))continue;
          String label=pkg;
          try{label=pm.getApplicationLabel(pm.getApplicationInfo(pkg,0)).toString();}catch(Exception e){}
          apps.put(a(pkg,label));
        }
        return apps;
      }
      case "release":{
        if(!Delivery.primary(c))throw new Exception("Only the default SMS app can write to the system inbox");
        long id=r.getLong(1);JSONArray m=row(id);
        Delivery.incoming(c,m.getString(0),m.getString(1),m.getLong(3),r.getInt(2));
        db.execSQL("DELETE FROM local_sms WHERE message_id=?",new Object[]{id});
        break;
      }
      case "open":{
        String src=r.getString(1);
        Intent in;
        if(src.equals("SMS")||src.equals("Sent"))in=new Intent(Intent.ACTION_SENDTO,Uri.fromParts("smsto",r.getString(2),null));
        else{
          String pkg=src.equals("MMS")?Telephony.Sms.getDefaultSmsPackage(c):src;
          in=pkg==null||pkg.equals(c.getPackageName())?null:c.getPackageManager().getLaunchIntentForPackage(pkg);
        }
        if(in==null)throw new Exception("Messaging app unavailable");
        c.startActivity(in);break;
      }
      case "externalSms":
        c.startActivity(new Intent(Intent.ACTION_SENDTO,Uri.fromParts("smsto",r.getString(1),null))
            .putExtra("sms_body",r.getString(2)));break;
      case "send":Delivery.send(c,r.getString(1),r.getString(2));break;
      default:throw new Exception("Unknown platform call");
    }
    return true;
  }
}
