package local.filter;

import android.app.*;
import android.app.job.*;
import android.content.*;
import android.os.*;
import android.net.Uri;
import java.util.Calendar;
import java.util.concurrent.*;
import org.json.*;
import static local.filter.Core.*;

// Android storage, alarm and telephony boundary. Rust selects the disposition,
// reply permission, rate limits, prompt and accepted output.
public final class DispatchJob extends JobService {
  static final int DELIVERY=3101, REPLY=3102, ENGINE=3104;
  static final ExecutorService sms=Executors.newSingleThreadExecutor();
  static String norm(String n)throws Exception{return (String)invoke("normalize","number",n);}

  static final class Host {
    final Context c;
    Host(Context app){c=app;}
    private native String dispatch(String input);
    Object run(JSONArray action)throws Exception{
      JSONObject packet=j("action",action,"primary",Delivery.primary(c),"hold",p.getBoolean("localJunk",true),
          "strict",on("strictArea"),"override",on("manualOverride"),"sensitive",p.getBoolean("aiSensitive",false),"instructions",p.getString("aiInstructions",""),"learnTone",p.getBoolean("aiLearnTone",true),"toneNotes",p.getString("aiTone",""),"mask",p.getBoolean("aiMask",false),"limit",p.getInt("aiMaxReplies",3),"cooldownSec",p.getInt("aiCooldownSec",60),"areas",filters().optBoolean("areas",true),"connection",Models.connection(),
          "now",System.currentTimeMillis(),"jitter",ThreadLocalRandom.current().nextInt(10001),
          "engine",new JSONObject(p.getString("engine","{}")),"zone",java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis())/60000);
      JSONArray categories=new JSONArray();
      for(int i=0;i<5;i++)categories.put(p.getBoolean("aiCat"+i,i==0));
      packet.put("aiCats",categories);
      packet.put("dailyDigest",on("dailyDigest"));
      packet.put("keywordOnly",on("keywordOnly"));
      packet.put("contactsReadable",c.checkSelfPermission(android.Manifest.permission.READ_CONTACTS)==0);
      packet.put("visible",Smart.visible);
      packet.put("backgroundReply",get("backgroundReply"));
      JSONObject result=new JSONObject("{\"data\":"+dispatch(packet.toString())+"}");
      Object data=result.get("data");
      if(data instanceof JSONObject&&((JSONObject)data).has("error"))throw new Exception(((JSONObject)data).getString("error"));
      return data;
    }
    private String platform(String input){
      try{return j("value",effect(new JSONArray(input))).toString();}
      catch(Exception e){String why=e.getMessage();return j("error",why==null||why.isEmpty()?e.getClass().getSimpleName():why).toString();}
    }
    Object effect(JSONArray r)throws Exception{
      switch(r.getString(0)){
        case "exec":case "query":{
          JSONArray params=r.getJSONArray(2);String[] args=new String[params.length()];
          for(int i=0;i<args.length;i++)args[i]=params.getString(i);
          if("query".equals(r.getString(0)))return query(r.getString(1),args);
          db.execSQL(r.getString(1),args);break;
        }
        case "contact":return Lists.contact(c,r.getString(1));
        case "contactName":{
          if(c.checkSelfPermission(android.Manifest.permission.READ_CONTACTS)!=0)return "";
          try(android.database.Cursor q=c.getContentResolver().query(Uri.withAppendedPath(android.provider.ContactsContract.PhoneLookup.CONTENT_FILTER_URI,Uri.encode(r.getString(1))),
              new String[]{android.provider.ContactsContract.PhoneLookup.DISPLAY_NAME},null,null,null)){
            return q!=null&&q.moveToFirst()&&q.getString(0)!=null?q.getString(0):"";
          }catch(Exception e){return "";}
        }
        case "publish":{
          JSONArray m=r.getJSONArray(1);
          try{Delivery.incoming(c,m.getString(0),m.getString(1),m.getLong(3),m.getInt(5));}
          catch(Exception e){error(c,e);return false;}
          break;
        }
        case "alert":{
          JSONArray m=r.getJSONArray(2);
          try{alert(c,r.getLong(1),m.getString(0),r.getString(4),m.getInt(2),r.getBoolean(3));}catch(Exception e){error(c,e);}
          break;
        }
        case "schedule":schedule(c);break;
        case "aiNote":status(c,r.getString(1),r.getString(2));break;
        case "send":
          status(c,r.getString(1),"Submitting SMS");
          return Delivery.submitSms(c,r.getString(1),r.getString(2),p.getInt("defaultSim",-1),r,-1);
        // Group (and picture) sends from scheduled sends and automations.
        case "sendMms":{
          if(r.length()>4)Delivery.sendMms(c,r.getJSONArray(1),r.getString(2),r.getLong(3),r.getInt(4));
          else Delivery.sendMms(c,r.getJSONArray(1),r.getString(2),r.getLong(3));
          break;
        }
        // Automation sends: chat apps through their own reply action, texts on the chosen SIM.
        case "engineSend":{
          JSONObject o=r.getJSONObject(1);String text=o.getString("text");
          if("chat".equals(o.getString("channel"))){Chats.reply(c,o.getString("source"),o.getString("sender"),text);break;}
          Object to=o.get("to");
          if(to instanceof JSONArray)Delivery.sendMms(c,(JSONArray)to,text,o.optLong("thread",-1));
          else Delivery.sendNow(c,(String)to,text,o.optInt("sub",-1));
          break;
        }
        case "propose":{
          final JSONObject job=r.getJSONObject(1);
          sms.execute(()->{
            String answer="",why="";
            try{answer=model(c,a(Models.connection(),job.getString("prompt")));}
            catch(Exception e){why=e.getMessage()==null?e.getClass().getSimpleName():e.getMessage();}
            try{change(c,a("engineProposal",job,answer,why));refresh(c);}catch(Exception e){error(c,e);}
          });
          break;
        }
        case "http":{
          final String method=r.getString(1),url=r.getString(2),body=r.getString(3),key=r.getString(4),flow=r.getString(5);
          sms.execute(()->{
            String result;
            try{
              java.net.HttpURLConnection h=(java.net.HttpURLConnection)new java.net.URL(url).openConnection();
              h.setConnectTimeout(5000);h.setReadTimeout(5000);h.setInstanceFollowRedirects(false);
              h.setRequestMethod(method.isEmpty()?"POST":method);
              if(!"GET".equals(method)){h.setDoOutput(true);h.setRequestProperty("Content-Type","application/json");h.getOutputStream().write(body.getBytes("UTF-8"));}
              result="HTTP "+h.getResponseCode();h.disconnect();
            }catch(Exception e){result="failed: "+e.getClass().getSimpleName();}
            try{db.execSQL("INSERT INTO journal(stamp,key,flow,kind,detail) VALUES(?,?,?,?,?)",new Object[]{System.currentTimeMillis(),key,flow,"hook",url+" · "+result});refresh(c);}catch(Exception e){error(c,e);}
          });
          break;
        }
        case "enginePref":{
          JSONObject cur=new JSONObject(p.getString("engine","{}")),o=r.getJSONObject(1);
          for(java.util.Iterator<String> k=o.keys();k.hasNext();){String n=k.next();cur.put(n,o.get(n));}
          p.edit().putString("engine",cur.toString()).apply();break;
        }
        case "engineTimer":engineAt(c,r.getLong(1));break;
        case "handoff":{
          String key=r.getString(1);status(c,key,"Handed to you");
          NotificationManager nm=c.getSystemService(NotificationManager.class);
          nm.createNotificationChannel(new NotificationChannel("handoff","Conversations handed to you",4));
          PendingIntent open=PendingIntent.getActivity(c,key.hashCode(),new Intent(c,Notice.class).putExtra("draft",key),PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
          nm.notify("handoff",key.hashCode(),new Notification.Builder(c,"handoff").setSmallIcon(android.R.drawable.ic_dialog_email).setContentTitle("Handed to you · "+key).setContentText(r.getString(2)).setContentIntent(open).setAutoCancel(true).build());
          break;
        }
        case "notify":{
          int id=r.getInt(1);String key=r.getString(2);
          NotificationManager nm=c.getSystemService(NotificationManager.class);
          nm.createNotificationChannel(new NotificationChannel("drafts","Suggested replies",3));
          PendingIntent open=PendingIntent.getActivity(c,id,new Intent(c,Notice.class).putExtra("draft",key),PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
          nm.notify("draft",id,new Notification.Builder(c,"drafts").setSmallIcon(android.R.drawable.ic_dialog_email).setContentTitle("Draft ready").setContentText("Open to review and edit").setContentIntent(open).setAutoCancel(true).build());
          break;
        }
        default:throw new Exception("Unexpected Android operation");
      }
      return true;
    }
  }
  static synchronized Object change(Context c,JSONArray action)throws Exception{
    return new Host(c).run(action);
  }
  static synchronized void finishMessage(Context c,long id)throws Exception{
    change(c,a("finish",id));
    refresh(c);
  }
  // Bounded CPU hold so receiving, AI generation and sending finish with the screen off.
  static final long WAKE_MS=120000L;
  static PowerManager.WakeLock hold(Context c){
    try{
      PowerManager pm=c.getSystemService(PowerManager.class);
      if(pm==null)return null;
      PowerManager.WakeLock w=pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"local.filter:reply");
      w.setReferenceCounted(false);
      w.acquire(WAKE_MS);
      return w;
    }catch(RuntimeException unavailable){return null;}
  }
  static void release(PowerManager.WakeLock w){
    try{if(w!=null&&w.isHeld())w.release();}catch(RuntimeException ignored){}
  }
  // Serializes the delivery and reply drains so an alarm and a job that both fire
  // never process the same queued reply at the same time.
  static final Object DRAIN=new Object(), DELIVERY_DRAIN=new Object();

  static PendingIntent wake(Context c,int id){
    String kind=id==DELIVERY?"delivery":"reply";
    return PendingIntent.getBroadcast(c,id,new Intent(c,Alarm.class).setAction("local.filter.WAKE."+kind).putExtra("kind",kind),
        PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
  }
  static synchronized void schedule(Context c){
    try{
      JobScheduler jobs=c.getSystemService(JobScheduler.class);
      AlarmManager am=c.getSystemService(AlarmManager.class);
      ComponentName service=new ComponentName(c,DispatchJob.class);
      for(int id:new int[]{DELIVERY,REPLY}){
        JSONArray q=query(id==DELIVERY?"SELECT deadline FROM delivery ORDER BY deadline LIMIT 1":"SELECT due FROM replies WHERE due>=0 ORDER BY due LIMIT 1");
        PendingIntent pi=wake(c,id);
        if(q.length()==0){
          if(am!=null)am.cancel(pi);
          continue;
        }
        long due=q.getJSONArray(0).getLong(0);
        long delay=Math.max(0,due-System.currentTimeMillis());
        boolean scheduled=false;
        // Work that is due now asks Android for expedited execution (not allowed together with persisted).
        if(delay==0&&Build.VERSION.SDK_INT>=31){
          try{scheduled=jobs.schedule(new JobInfo.Builder(id,service).setExpedited(true).build())==JobScheduler.RESULT_SUCCESS;}
          catch(RuntimeException quota){scheduled=false;}
        }
        if(!scheduled){
          JobInfo info=new JobInfo.Builder(id,service).setPersisted(true)
            .setMinimumLatency(delay).setOverrideDeadline(delay+1500).build();
          if(jobs.schedule(info)!=JobScheduler.RESULT_SUCCESS)error(c,new Exception("Delivery scheduler unavailable"));
        }
        // Always arm a wake-up alarm too: JobScheduler defers plain jobs while the app is
        // backgrounded, closed or the screen is off (Doze / Samsung app sleeping).
        if(am!=null){
          long at=Math.max(due,System.currentTimeMillis());
          boolean exact=false;
          try{exact=Build.VERSION.SDK_INT<31||am.canScheduleExactAlarms();}catch(RuntimeException ignored){}
          try{
            if(exact)am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP,at,pi);
            else am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP,at,pi);
          }catch(SecurityException denied){am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP,at,pi);}
        }
      }
    }catch(Exception e){error(c,e);}
  }

  // Runs every due delivery, or the next due reply step. Safe to call from the job and the alarm.
  static void drain(Context c,boolean delivery){
    synchronized(delivery?DELIVERY_DRAIN:DRAIN){
      try{
        init(c);
        String now=String.valueOf(System.currentTimeMillis());
        JSONArray list=query(delivery?"SELECT id FROM delivery WHERE deadline<=?":"SELECT phone,id,generation,response,due,attempts FROM replies WHERE due>=0 AND due<=? ORDER BY due LIMIT 1",now);
        for(int i=0;i<list.length();i++){
          JSONArray j=list.getJSONArray(i);
          if(delivery){finishMessage(c,j.getLong(0));continue;}
          try{reply(c,j);}catch(Exception e){error(c,e);}
          finally{db.execSQL("DELETE FROM replies WHERE phone=? AND id=? AND generation=? AND response=? AND due=?",new Object[]{j.getString(0),j.getLong(1),j.getLong(2),j.getString(3),j.getLong(4)});}
        }
      }catch(Exception e){error(c,e);}
      finally{schedule(c);}
    }
  }

  // Automation timers: JobScheduler always; an exact alarm too when the user allowed exact alarms.
  static void rearm(Context c){
    // Alarms do not survive a reboot or app update; re-arm pending deliveries and replies too.
    try{init(c);schedule(c);change(c,a("rearmScheduled"));digestAt(c);}catch(Exception e){error(c,e);}
  }
  static final int DIGEST=3105;
  static void digestAt(Context c){
    AlarmManager am=c.getSystemService(AlarmManager.class);
    PendingIntent alarm=PendingIntent.getBroadcast(c,DIGEST,new Intent(c,Alarm.class)
        .setAction("local.filter.DIGEST").putExtra("kind","digest"),
        PendingIntent.FLAG_UPDATE_CURRENT|PendingIntent.FLAG_IMMUTABLE);
    if(!on("dailyDigest")){
      am.cancel(alarm);
      c.getSystemService(NotificationManager.class).cancel("digest",DIGEST);
      return;
    }
    Calendar next=Calendar.getInstance();
    next.set(Calendar.HOUR_OF_DAY,9);next.set(Calendar.MINUTE,0);
    next.set(Calendar.SECOND,0);next.set(Calendar.MILLISECOND,0);
    if(next.getTimeInMillis()<=System.currentTimeMillis())next.add(Calendar.DATE,1);
    am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP,next.getTimeInMillis(),alarm);
  }
  static void digest(Context c)throws Exception{
    digestAt(c);
    if(!on("dailyDigest"))return;
    Calendar date=Calendar.getInstance();
    date.set(Calendar.HOUR_OF_DAY,0);date.set(Calendar.MINUTE,0);
    date.set(Calendar.SECOND,0);date.set(Calendar.MILLISECOND,0);
    long end=date.getTimeInMillis();
    if(p.getLong("digestDay",0)==end)return;
    date.add(Calendar.DATE,-1);
    JSONObject data=(JSONObject)change(c,a("digest",date.getTimeInMillis(),end));
    if(data.getInt("count")==0||!on("dailyDigest"))return;
    NotificationManager nm=c.getSystemService(NotificationManager.class);
    nm.createNotificationChannel(new NotificationChannel("digest","Daily spam digest",NotificationManager.IMPORTANCE_LOW));
    String text=data.getString("text");
    PendingIntent open=PendingIntent.getActivity(c,DIGEST,new Intent(c,Notice.class).putExtra("digest",true),
        PendingIntent.FLAG_UPDATE_CURRENT|PendingIntent.FLAG_IMMUTABLE);
    nm.notify("digest",DIGEST,new Notification.Builder(c,"digest").setSmallIcon(android.R.drawable.ic_dialog_email)
        .setContentTitle("Daily spam digest").setContentText(text).setStyle(new Notification.BigTextStyle().bigText(text))
        .setVisibility(Notification.VISIBILITY_PRIVATE).setContentIntent(open).setAutoCancel(true).build());
    p.edit().putLong("digestDay",end).apply();
  }
  static void engineAt(Context c,long due){
    long delay=Math.max(0,due-System.currentTimeMillis());
    JobInfo info=new JobInfo.Builder(ENGINE,new ComponentName(c,DispatchJob.class)).setPersisted(true)
      .setMinimumLatency(delay).setOverrideDeadline(delay+60000).build();
    if(c.getSystemService(JobScheduler.class).schedule(info)!=JobScheduler.RESULT_SUCCESS)error(c,new Exception("Automation scheduler unavailable"));
    AlarmManager am=c.getSystemService(AlarmManager.class);
    if(am!=null&&(Build.VERSION.SDK_INT<31||am.canScheduleExactAlarms()))
      am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP,due,PendingIntent.getBroadcast(c,ENGINE,new Intent(c,Alarm.class),PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT));
  }
  static void engineRun(Context c){
    sms.execute(()->{try{change(c,a("engineTimers"));refresh(c);}catch(Exception e){error(c,e);}});
  }
  public static final class Alarm extends BroadcastReceiver{
    public void onReceive(Context c,Intent i){
      final Context app=c.getApplicationContext();
      final String kind=i==null||i.getStringExtra("kind")==null?"engine":i.getStringExtra("kind");
      final PendingResult done=goAsync();
      final PowerManager.WakeLock w=hold(app);
      ("delivery".equals(kind)?io:sms).execute(()->{
        try{
          init(app);
          if("digest".equals(kind))digest(app);
          else if("delivery".equals(kind))drain(app,true);
          else if("reply".equals(kind))drain(app,false);
          else{change(app,a("engineTimers"));refresh(app);}
        }catch(Exception e){error(app,e);}
        finally{
          release(w);
          done.finish();
        }
      });
    }
  }
  static String model(Context c,JSONArray input)throws Exception{
    String route=input.getString(0),prompt=input.getString(1);
    if(route.isEmpty())return Models.local(c,prompt,400);
    String provider=get("preferred");
    return Models.request(provider,get("model"+provider),on("responses"),prompt,false,route,input.optBoolean(2,true));
  }
  // Per-conversation AI status the thread screen shows: generating, scheduled, sent or failed with a reason.
  static void status(Context c,String phone,String text){
    p.edit().putString("ai:"+phone,java.text.DateFormat.getTimeInstance(3).format(new java.util.Date())+" - "+text).apply();
    refresh(c);
  }
  private static void reply(Context c,JSONArray job)throws Exception{
    String phone=job.getString(0);
    try{
      Object prompt=change(c,a("step",job));
      if(prompt instanceof JSONArray){
        JSONArray request=(JSONArray)prompt;
        String route=request.getString(0);
        String label=route.isEmpty()?"Phone API":("External API - "+get("model"+get("preferred")));
        status(c,phone,label+" generating reply");
        String answer;
        try { answer=model(c,request); }
        catch(Exception e){
          boolean paused=Models.backgroundBlocked(e);
          boolean temporary=e instanceof Models.Temporary || e instanceof java.net.SocketException
              || e instanceof java.net.SocketTimeoutException || e instanceof java.net.UnknownHostException
              || e.getCause() instanceof TimeoutException;
          long delay=e instanceof Models.Temporary ? ((Models.Temporary)e).retryMs : 0;
          if((paused || temporary) && Boolean.TRUE.equals(change(c,a("deferModel",job,paused?"foreground":"retry",delay))))return;
          throw e;
        }
        Object result=change(c,a("step",job,answer));
        if(result instanceof String)status(c,phone,label+" - "+result);
      }
    }catch(Exception e){
      String why=e.getMessage();
      boolean sending=!job.getString(3).isEmpty();
      if(why==null||why.isEmpty())why=e.getClass().getSimpleName();
      if(sending && why.contains("getGroupIdLevel1"))why="Phone denied SIM access. Check the default SMS SIM.";
      if(sending && c.checkSelfPermission(android.Manifest.permission.SEND_SMS)!=0)why="Allow Send SMS under Background replies.";
      status(c,phone,(sending?"SMS not submitted - ":"Failed: ")+why);
      throw e;
    }
    refresh(c);
  }
  public boolean onStartJob(JobParameters job){
    init(this);
    if(job.getJobId()==ENGINE){
      sms.execute(()->{
        PowerManager.WakeLock w=hold(this);
        try{change(this,a("engineTimers"));refresh(this);}catch(Exception e){error(this,e);}
        finally{release(w);new Handler(Looper.getMainLooper()).post(()->jobFinished(job,false));}
      });return true;
    }
    boolean delivery=job.getJobId()==DELIVERY;
    (delivery?io:sms).execute(()->{
      PowerManager.WakeLock w=hold(this);
      try{drain(this,delivery);}
      finally{release(w);new Handler(Looper.getMainLooper()).post(()->jobFinished(job,false));}
    });return true;
  }
  public boolean onStopJob(JobParameters p){return true;}
}
