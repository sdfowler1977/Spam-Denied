package local.filter;

import static local.filter.Core.*;
import android.app.*;
import android.content.*;
import android.database.*;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.provider.Telephony;
import android.telephony.SmsManager;
import java.io.*;
import java.util.*;
import org.json.*;

// Private PDU storage. Only Android receives the write URI. Viewers get a
// single extracted part, never the enclosing message or the SMS database.
public final class MediaFiles extends ContentProvider {
  static File file(Context c,String name)throws FileNotFoundException{
    if(name==null||!name.matches("(?i)[0-9a-zA-Z_-]{1,48}\\.(pdu|tmp|send|att|jpg|jpeg|png|webp|gif|heic|heif|bmp|m4a|3gp|mp4|webm|mov|mkv|m4v|mp3|ogg|wav|aac|amr|pdf|docx|txt|[0-9]{1,3})"))throw new FileNotFoundException();
    File dir=new File(c.getFilesDir(),"media");dir.mkdirs();
    return new File(dir,name);
  }
  static Uri uri(Context c,String name){
    return new Uri.Builder().scheme("content").authority(c.getPackageName()+".media").appendPath(name).build();
  }
  public boolean onCreate(){return true;}
  public Cursor query(Uri u,String[] columns,String where,String[] args,String sort){
    try{
      File f=file(getContext(),u.getLastPathSegment());
      if(columns==null)columns=new String[]{OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE};
      MatrixCursor out=new MatrixCursor(columns);MatrixCursor.RowBuilder row=out.newRow();
      for(String col:columns)row.add(OpenableColumns.DISPLAY_NAME.equals(col)?f.getName():OpenableColumns.SIZE.equals(col)?Long.valueOf(f.length()):null);
      return out;
    }catch(Exception e){return null;}
  }
  public String getType(Uri u){
    String seg=u==null?null:u.getLastPathSegment();
    if(seg==null)return "application/octet-stream";
    String low=seg.toLowerCase(Locale.US);
    if(low.endsWith(".jpg")||low.endsWith(".jpeg"))return "image/jpeg";
    if(low.endsWith(".png"))return "image/png";
    if(low.endsWith(".webp"))return "image/webp";
    if(low.endsWith(".gif"))return "image/gif";
    if(low.endsWith(".heic"))return "image/heic";
    if(low.endsWith(".heif"))return "image/heif";
    if(low.endsWith(".bmp"))return "image/bmp";
    if(low.endsWith(".3gp"))return "video/3gpp";
    if(low.endsWith(".mp4"))return "video/mp4";
    if(low.endsWith(".webm"))return "video/webm";
    if(low.endsWith(".mov"))return "video/quicktime";
    if(low.endsWith(".mkv"))return "video/x-matroska";
    if(low.endsWith(".m4v"))return "video/x-m4v";
    if(low.endsWith(".m4a"))return "audio/mp4";
    if(low.endsWith(".mp3"))return "audio/mpeg";
    if(low.endsWith(".ogg"))return "audio/ogg";
    if(low.endsWith(".wav"))return "audio/wav";
    if(low.endsWith(".aac"))return "audio/aac";
    if(low.endsWith(".amr"))return "audio/amr";
    if(low.endsWith(".pdf"))return "application/pdf";
    if(low.endsWith(".docx"))return "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    if(low.endsWith(".txt"))return "text/plain";
    return "application/octet-stream";
  }
  public Uri insert(Uri u,ContentValues values){throw new UnsupportedOperationException();}
  public int delete(Uri u,String w,String[] a){throw new UnsupportedOperationException();}
  public int update(Uri u,ContentValues v,String w,String[] a){throw new UnsupportedOperationException();}
  public ParcelFileDescriptor openFile(Uri u,String mode)throws FileNotFoundException{
    String name=u.getLastPathSegment();
    File target=file(getContext(),name);
    if(name.endsWith(".tmp")&&mode.contains("w"))return ParcelFileDescriptor.open(target,ParcelFileDescriptor.MODE_CREATE|ParcelFileDescriptor.MODE_TRUNCATE|ParcelFileDescriptor.MODE_WRITE_ONLY);
    if(!mode.equals("r")||name.endsWith(".tmp")||name.endsWith(".pdu"))throw new FileNotFoundException();
    return ParcelFileDescriptor.open(target,ParcelFileDescriptor.MODE_READ_ONLY);
  }
  static void retrieve(Context c,long stamp)throws Exception{
    if(!Delivery.primary(c))throw new IOException("Select Spam Denied as default SMS app first");
    try(Cursor r=db.rawQuery("SELECT pdu,subscription FROM media WHERE stamp=?",new String[]{Long.toString(stamp)})){
      if(!r.moveToFirst())throw new IOException("Notification missing");
      String parsed=mms(r.getBlob(0));
      if("null".equals(parsed))throw new IOException("Unsupported carrier notification");
      String url=new JSONObject(parsed).getString("location");
      int sub=r.getInt(1);
      SmsManager mgr=Delivery.smsManager(c,sub);
      Uri output=uri(c,stamp+".tmp");
      Intent result=new Intent(c,Received.class).setData(output).putExtra("stamp",stamp);
      PendingIntent pi=PendingIntent.getBroadcast(c,0,result,PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_ONE_SHOT);
      mgr.downloadMultimediaMessage(c,url,output,null,pi);
    }
  }
  static JSONArray parts(Context c,long stamp)throws Exception{
    File f=file(c,stamp+".pdu");
    if(f.length()>16777216L)throw new IOException("MMS exceeds the viewer size limit");
    byte[] bytes=new byte[(int)f.length()];
    try(DataInputStream in=new DataInputStream(new FileInputStream(f))){in.readFully(bytes);}
    String raw=mms(bytes);
    if("null".equals(raw))throw new IOException("Unsupported or incomplete MMS");
    JSONArray list=new JSONObject(raw).getJSONArray("parts");
    for(int i=0;i<list.length();i++){
      JSONArray part=list.getJSONArray(i);
      if(!part.getString(0).equals("text/plain")){
        try(FileOutputStream out=new FileOutputStream(file(c,stamp+"."+i))){
          out.write(bytes,part.getInt(1),part.getInt(2));
        }
      }
    }
    return list;
  }
  // Find the Android thread this MMS belongs to from its real participants (From, To, Cc),
  // store it on the message, and record group members so group threads are recognized.
  // Compare addresses by their digits (last 10), so +1, formatting and normalization differences match.
  static String addrKey(String n){
    String d=n==null?"":n.replaceAll("[^0-9]","");
    return d.length()>10?d.substring(d.length()-10):(d.isEmpty()&&n!=null?n.trim():d);
  }
  // Find the thread this MMS belongs to from its real participants (From, To, Cc),
  // store it on the message, and record group members so group threads are recognized.
  static void resolveMmsThread(Context c,long mid,String from,JSONObject pdu){
    if(mid<=0)return;
    try{
      long current=0;
      try(Cursor q=db.rawQuery("SELECT thread FROM messages WHERE id=?",new String[]{Long.toString(mid)})){
        if(q.moveToFirst())current=q.getLong(0);
      }
      boolean fromKnown=from!=null&&from.matches("[+0-9() .-]{3,}")&&!"Carrier".equals(from);
      // Full participant set: From + To + Cc, keyed by the last 10 digits.
      LinkedHashSet<String> candidates=new LinkedHashSet<>();
      LinkedHashSet<String> recipients=new LinkedHashSet<>();
      LinkedHashSet<String> candKeys=new LinkedHashSet<>();
      if(fromKnown){candidates.add(DispatchJob.norm(from));candKeys.add(addrKey(DispatchJob.norm(from)));}
      if(pdu!=null)for(String k:new String[]{"to","cc"}){
        JSONArray arr=pdu.optJSONArray(k);
        if(arr!=null)for(int i=0;i<arr.length();i++){
          String n=arr.optString(i,"");
          if(n.matches("[+0-9() .-]{3,}")){
            String nn=DispatchJob.norm(n);
            recipients.add(addrKey(nn));candidates.add(nn);candKeys.add(addrKey(nn));
          }
        }
      }
      // Always look for an existing group thread first, whatever To+Cc holds: its members must all
      // be among the participants, with at most one extra participant (the user's own number).
      long tid=0;int best=-1;
      java.util.Map<Long,LinkedHashSet<String>> groups=new java.util.LinkedHashMap<>();
      try(Cursor q=db.rawQuery("SELECT thread,address FROM members WHERE thread IN (SELECT thread FROM members GROUP BY thread HAVING count(*)>1)",null)){
        while(q.moveToNext()){
          long g=q.getLong(0);
          LinkedHashSet<String> set=groups.get(g);
          if(set==null){set=new LinkedHashSet<>();groups.put(g,set);}
          set.add(addrKey(q.getString(1)));
        }
      }
      for(java.util.Map.Entry<Long,LinkedHashSet<String>> e:groups.entrySet()){
        LinkedHashSet<String> set=e.getValue();
        if(set.size()<2||!candKeys.containsAll(set))continue;
        if(candKeys.size()<set.size()||candKeys.size()-set.size()>1)continue;
        if(set.size()>best){best=set.size();tid=e.getKey();}
      }
      if(tid>0){
        // Existing group: use its thread; leave its members untouched.
        db.execSQL("UPDATE messages SET thread=? WHERE id=?",new Object[]{tid,mid});
        return;
      }
      // No existing group. Create a new group thread only when To+Cc lists >= 2 addresses and the
      // user's own number is known and was actually stripped, so the participants are verified.
      LinkedHashSet<String> ownKeys=new LinkedHashSet<>();
      try{
        android.telephony.SubscriptionManager sm=c.getSystemService(android.telephony.SubscriptionManager.class);
        java.util.List<android.telephony.SubscriptionInfo> sims=sm==null?null:sm.getActiveSubscriptionInfoList();
        if(sims!=null)for(android.telephony.SubscriptionInfo si:sims){
          String own=si.getNumber();
          if(own!=null&&!own.isEmpty())ownKeys.add(addrKey(DispatchJob.norm(own)));
        }
      }catch(Exception ignored){}
      LinkedHashSet<String> others=new LinkedHashSet<>();
      boolean stripped=false;
      for(String n:candidates){
        if(ownKeys.contains(addrKey(n)))stripped=true;else others.add(n);
      }
      LinkedHashSet<String> otherKeys=new LinkedHashSet<>();
      for(String n:others)otherKeys.add(addrKey(n));
      if(recipients.size()>=2&&!ownKeys.isEmpty()&&stripped&&otherKeys.size()>=2){
        try{tid=Telephony.Threads.getOrCreateThreadId(c,others);}catch(Exception ignored){}
        if(tid>0){
          db.execSQL("UPDATE messages SET thread=? WHERE id=?",new Object[]{tid,mid});
          for(String n:others)db.execSQL("INSERT OR IGNORE INTO members VALUES(?,?)",new Object[]{tid,n});
        }
        return;
      }
      // Otherwise leave the stored thread alone (fill it only if missing).
      if(current==0&&fromKnown){
        long f=Core.threadOf(from);
        if(f>0)db.execSQL("UPDATE messages SET thread=? WHERE id=?",new Object[]{f,mid});
      }
    }catch(Exception ignored){}
  }
  // After a download resolves the real sender, bring that conversation (or its group) back
  // out of Archive; the initial notification may have been stored under "Carrier".
  static void unarchiveMms(long mid,String sender){
    try{
      long tid=0;
      try(Cursor q=db.rawQuery("SELECT thread FROM messages WHERE id=?",new String[]{Long.toString(mid)})){
        if(q.moveToFirst())tid=q.getLong(0);
      }
      String key=sender==null?"":DispatchJob.norm(sender);
      db.execSQL("UPDATE thread_meta SET archived=0 WHERE archived=1 AND (thread_key=? OR thread_key=?)",new Object[]{key,"group:"+tid});
      if(tid>0)db.execSQL("UPDATE messages SET archived=0 WHERE (sender=? OR thread=?) AND archived=1",new Object[]{key,tid});
      else db.execSQL("UPDATE messages SET archived=0 WHERE sender=? AND archived=1",new Object[]{key});
    }catch(Exception ignored){}
  }
  public static final class Received extends BroadcastReceiver {
    public void onReceive(Context c,Intent in){
      int code=getResultCode();long stamp=in.getLongExtra("stamp",0);
      PendingResult result=goAsync();
      final android.os.PowerManager.WakeLock awake=DispatchJob.hold(c.getApplicationContext());
      io.execute(()->{
        try{
          init(c);File tmp=file(c,stamp+".tmp");
          if(code!=Activity.RESULT_OK||!tmp.renameTo(file(c,stamp+".pdu")))throw new IOException("MMS download failed ("+code+")");
          JSONArray list=parts(c,stamp);
          p.edit().putString("mms"+stamp,"Ready").apply();
          String parsed=mms(java.nio.file.Files.readAllBytes(file(c,stamp+".pdu").toPath()));
          String from="Carrier";
          JSONObject pdu=null;
          if(parsed!=null&&!"null".equals(parsed)){
            pdu=new JSONObject(parsed);
            String f=pdu.optString("from","");
            if(!f.isEmpty())from=DispatchJob.norm(f);
          }
          StringBuilder textBody=new StringBuilder();
          for(int i=0;i<list.length();i++){
            JSONArray pt=list.getJSONArray(i);
            if("text/plain".equals(pt.getString(0))){
              if(textBody.length()>0)textBody.append("\n");
              textBody.append(pt.optString(3,""));
            }
          }
          String finalBody=textBody.length()>0?textBody.toString():"MMS attachment received";
          long mid=-1;
          try(Cursor q=db.rawQuery("SELECT id FROM messages WHERE stamp=? AND source='MMS' LIMIT 1",new String[]{Long.toString(stamp)})){
            if(q.moveToFirst())mid=q.getLong(0);
          }
          if(mid<0)mid=Core.insert(from,finalBody,stamp,"MMS",j("category",0,"reason","MMS received"),0,0,0);
          else db.execSQL("UPDATE messages SET sender=?,body=?,reason=CASE WHEN reason='MMS download failed' THEN 'MMS received' ELSE reason END WHERE id=?",new Object[]{from,finalBody,mid});
          // A download that lands after the 10-minute hold already released the message must be
          // processed again on its real content: put it back in delivery.
          if(mid>0)db.execSQL("INSERT OR IGNORE INTO delivery VALUES(?,?)",new Object[]{mid,System.currentTimeMillis()});
          resolveMmsThread(c,mid,from,pdu);
          unarchiveMms(mid,from);
          for(int i=0;i<list.length();i++){
            JSONArray pt=list.getJSONArray(i);
            String pmime=pt.getString(0);
            if("text/plain".equals(pmime))continue;
            String pname=pt.optString(4,"");
            if(pname.isEmpty())pname="part-"+i+"."+pmime.substring(pmime.indexOf('/')+1);
            String pfile=stamp+"."+i;
            String extracted="";
            try{
              byte[] pb=java.nio.file.Files.readAllBytes(file(c,pfile).toPath());
              if(pmime.startsWith("audio/")){
                try{String tk="carrier:"+pfile;Transcribe.run(c,uri(c,pfile),tk);extracted=get("transcript:"+tk);}catch(Exception ignored){}
              }else{
                JSONObject ex=(JSONObject)invoke("extractDoc","name",pname,"mime",pmime,"data",android.util.Base64.encodeToString(pb,android.util.Base64.NO_WRAP));
                if(ex!=null&&ex.optBoolean("ok"))extracted=ex.optString("text","");
              }
            }catch(Exception ignored){}
            db.execSQL("INSERT INTO attachments(message_id,name,mime,path,text,stamp) VALUES(?,?,?,?,?,?)",
              new Object[]{mid,pname,pmime,pfile,extracted,stamp});
          }
          if(mid>0){
            DispatchJob.finishMessage(c,mid);
          }
        }catch(Exception e){
          p.edit().putString("mms"+stamp,"Download or format error").apply();error(c,e);
          try(Cursor q=db.rawQuery("SELECT id,sender FROM messages WHERE stamp=? AND source='MMS' LIMIT 1",new String[]{Long.toString(stamp)})){
            if(q.moveToFirst()){
              long fid=q.getLong(0);
              db.execSQL("UPDATE messages SET reason='MMS download failed' WHERE id=?",new Object[]{fid});
              unarchiveMms(fid,q.getString(1));
              DispatchJob.finishMessage(c,fid);
            }
          }catch(Exception ignored){}
        }
        finally{Core.refresh(c);DispatchJob.release(awake);result.finish();}
      });
    }
  }
}
