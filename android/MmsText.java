package local.filter;

import static local.filter.Core.*;

import android.app.job.*;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.provider.Telephony;
import org.json.*;

// Read text already downloaded by the user's messaging app. No attachment streams,
// carrier retrieval, provider writes, or default-app changes.
public final class MmsText extends JobService {
  private static final int JOB = 2816;
  private static final String[] COLUMNS = {"_id","date","thread_id","read"};
  private static final String RETRIEVED = "m_type=132";
  private static final String FROM = "type=137";
  private static final Uri INBOX = Telephony.Mms.Inbox.CONTENT_URI;

  private static Uri part(long id, String path) {
    return ContentUris.withAppendedId(Telephony.Mms.CONTENT_URI,id).buildUpon().appendPath(path).build();
  }

  static JSONArray read(Context c, Cursor message) throws Exception {
    ContentResolver cr = c.getContentResolver();
    long id = message.getLong(0);
    StringBuilder text = new StringBuilder();
    try (Cursor parts = cr.query(part(id,"part"),new String[]{"text"},
        "ct=?",new String[]{"text/plain"},"seq ASC, _id ASC")) {
      if (parts == null) throw new IllegalStateException("MMS parts unavailable");
      while (parts.moveToNext()) {
        String line = parts.getString(0);
        if (line == null || line.trim().isEmpty()) continue;
        if (text.length()>0) text.append('\n');
        text.append(line);
      }
    }
    if (text.length()==0) return null;
    String sender = "";
    try (Cursor address = cr.query(part(id,"addr"),new String[]{"address"},FROM,null,null)) {
      if (address != null && address.moveToFirst() && !address.isNull(0)) sender=address.getString(0);
    }
    if (sender.isEmpty() || sender.equals("insert-address-token")) return null;
    return a(sender,text.toString(),0,message.getLong(1)*1000L,"MMS",message.getLong(2),message.getInt(3));
  }

  static JSONArray latest(Context c, boolean mms) throws Exception {
    ContentResolver cr = c.getContentResolver();
    if (mms) {
      try (Cursor rows = cr.query(INBOX,COLUMNS,RETRIEVED,null,"date DESC, _id DESC")) {
        if (rows == null || !rows.moveToFirst()) return null;
        return read(c,rows);
      }
    }
    try (Cursor row = cr.query(Telephony.Sms.Inbox.CONTENT_URI,
        new String[]{"address","body","date","thread_id"},null,null,"date DESC, _id DESC")) {
      if (row == null || !row.moveToFirst() || row.isNull(1)) return null;
      return a(row.isNull(0)?"":row.getString(0), row.getString(1),0,row.getLong(2),"SMS",row.getLong(3));
    }
  }

  static boolean enabled(Context c) {
    return on("mmsWatch") && c.checkSelfPermission("android.permission.READ_SMS")==0;
  }

  static synchronized void set(Context c, boolean enable) throws Exception {
    if (!enable) {
      p.edit().putBoolean("mmsWatch",false).apply();
      c.getSystemService(JobScheduler.class).cancel(JOB);
      return;
    }
    if (enabled(c)) return;
    long newest;
    try (Cursor rows=c.getContentResolver().query(INBOX,new String[]{"_id"},null,null,"_id DESC")) {
      if (rows==null) throw new IllegalStateException("MMS unavailable");
      newest=rows.moveToFirst()?rows.getLong(0):0;
    }
    p.edit().putLong("mmsStart",newest).putLong("mmsLast",newest)
        .putBoolean("mmsWatch",true).apply();
    if (!schedule(c,true)) {
      p.edit().putBoolean("mmsWatch",false).apply();
      throw new IllegalStateException("Could not schedule MMS monitoring");
    }
  }

  private static synchronized boolean schedule(Context c, boolean replace) {
    if (!enabled(c)) return false;
    JobScheduler jobs=c.getSystemService(JobScheduler.class);
    if (!replace && jobs.getPendingJob(JOB)!=null) return true;
    JobInfo.Builder job=new JobInfo.Builder(JOB,new ComponentName(c,MmsText.class));
    for (Uri uri : new Uri[]{Telephony.Mms.CONTENT_URI,Telephony.MmsSms.CONTENT_URI}) {
      job.addTriggerContentUri(new JobInfo.TriggerContentUri(uri,
          JobInfo.TriggerContentUri.FLAG_NOTIFY_FOR_DESCENDANTS));
    }
    return jobs.schedule(job.setTriggerContentUpdateDelay(2000).setTriggerContentMaxDelay(8000)
        .build())==JobScheduler.RESULT_SUCCESS;
  }

  static void resume(Context context) {
    if (!enabled(context)) return;
    Context app=context.getApplicationContext();
    io.execute(() -> {
      try {
        schedule(app,false);
        scan(app);
      } catch (Exception e) {issue(app);}
    });
  }

  private static void issue(Context c) {
    error(c,new IllegalStateException("MMS text unavailable. Check SMS access and try again."));
  }

  // A new PDU may be visible before the sender and parts are ready. Revisit the
  // most recent IDs. The messages unique index makes rescans idempotent.
  private static void scan(Context c) throws Exception {
    if (!enabled(c)) return;
    long start=p.getLong("mmsStart",Long.MAX_VALUE);
    long last=p.getLong("mmsLast",start);
    int saved=0;
    try (Cursor rows=c.getContentResolver().query(INBOX,COLUMNS,RETRIEVED+" AND _id>?",
        new String[]{Long.toString(Math.max(start,last-16))},"_id ASC")) {
      if (rows==null) throw new IllegalStateException("MMS inbox unavailable");
      while (rows.moveToNext() && enabled(c)) {
        long id=rows.getLong(0);
        JSONArray row=read(c,rows);
        if (row!=null && query("SELECT 1 FROM messages WHERE source='MMS' AND stamp=? AND sender=? AND body=? LIMIT 1",
            row.getString(3),row.getString(0),row.getString(1)).length()==0) {
          Boolean prior=Smart.replied(c,row.getString(0),row.getLong(3),row.getLong(5));
          JSONObject result=Smart.classify(row,prior,"");
          if (!enabled(c) || p.getLong("mmsStart",-1)!=start) return;
          db.beginTransaction();
          try {
            long local=insert(row.getString(0),row.getString(1),row.getLong(3),"MMS",result,
                row.getInt(6),result.getInt("category")==4 && on("archive")?1:0,row.getLong(5));
            if (local>0) {
              Smart.remember(local,prior,result);
              saved++;
            }
            db.setTransactionSuccessful();
          } finally {db.endTransaction();}
        }
        last=Math.max(last,id);
      }
    }
    if (enabled(c) && p.getLong("mmsStart",-1)==start) p.edit().putLong("mmsLast",last).apply();
    if (saved>0) {refresh(c); Smart.drain(c);}
  }

  private volatile JobParameters running;
  public boolean onStartJob(JobParameters params) {
    init(this);
    if (!enabled(this)) return false;
    running=params;
    io.execute(() -> {
      boolean ok = true;
      try {scan(this);} catch (Exception failure) {issue(this); ok=false;}
      final boolean success=ok;
      new Handler(Looper.getMainLooper()).post(() -> {
        if (running!=params) return;
        running=null;
        if (!enabled(this)) jobFinished(params,false);
        else if (!success || !schedule(this,true)) jobFinished(params,true);
      });
    });
    return true;
  }

  public boolean onStopJob(JobParameters params) {
    running=null;
    return enabled(this);
  }

  public static final class Restart extends BroadcastReceiver {
    public void onReceive(Context c, Intent intent) {
      init(c);
      if(Intent.ACTION_TIMEZONE_CHANGED.equals(intent.getAction())||Intent.ACTION_TIME_CHANGED.equals(intent.getAction())){DispatchJob.digestAt(c);return;}
      DispatchJob.rearm(c);
      Smart.drain(c);
      if (enabled(c)) {
        schedule(c,false);
        resume(c);
      }
    }
  }
}
