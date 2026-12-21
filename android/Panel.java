package local.filter;

import static local.filter.Core.*;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.graphics.*;
import android.graphics.drawable.*;
import android.net.Uri;
import android.os.*;
import android.provider.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.text.DateFormat;
import java.util.*;
import org.json.*;

public class Panel extends Activity {
  int BG = 0xff061321,
      BG2 = 0xff0b1e2d,
      BG3 = 0xff050f1b,
      CARD = 0xff14263b,
      EDGE = 0xff284159,
      INK = 0xffeef5fc,
      SOFT = 0xffaec2d8,
      AQUA = 0xff6ddbf0,
      BUBBLE_OUT = 0xff7c4dff,
      BUBBLE_IN = 0xff2b2d31;
  static final android.util.LruCache<String,Bitmap> avatarCache=new android.util.LruCache<>(120);
  String avatarTarget="";

  static int blend(int c1,int c2,float t){
    t=Math.max(0f,Math.min(1f,t));
    int r=(int)(Color.red(c1)+(Color.red(c2)-Color.red(c1))*t);
    int g=(int)(Color.green(c1)+(Color.green(c2)-Color.green(c1))*t);
    int b=(int)(Color.blue(c1)+(Color.blue(c2)-Color.blue(c1))*t);
    return Color.rgb(r,g,b);
  }
  // Secondary text (timestamps, attachment previews) on a bubble: the readable ink at 80% alpha.
  static int secondaryInk(int bg){return (contrastInk(bg)&0x00ffffff)|0xcc000000;}
  static int contrastInk(int bg){
    double lum=(0.299*Color.red(bg)+0.587*Color.green(bg)+0.114*Color.blue(bg))/255.0;
    return lum>0.55?0xff101824:0xffeef5fc;
  }
  void computePalette(int bright,int customBg,int outC,int inC,int accC){
    float t=Math.max(0,Math.min(100,bright))/100f;
    if(customBg!=0){
      float[] hsv=new float[3];Color.colorToHSV(customBg,hsv);
      hsv[2]=0.06f+0.88f*t;
      BG=Color.HSVToColor(hsv);
    }else{
      BG=t<=0.5f?blend(0xff061321,0xff334155,t*2f):blend(0xff334155,0xfff1f5f9,(t-0.5f)*2f);
    }
    boolean light=contrastInk(BG)==0xff101824;
    BG2=light?blend(BG,0xffe2e8f0,0.35f):blend(BG,0xff1e293b,0.28f);
    BG3=light?blend(BG,0xffcbd5e1,0.45f):blend(BG,0xff020617,0.35f);
    CARD=light?blend(BG,0xffffffff,0.72f):blend(BG,0xffffffff,0.10f);
    EDGE=light?blend(BG,0xff64748b,0.30f):blend(BG,0xffffffff,0.20f);
    INK=light?0xff0f172a:0xffeef5fc;
    SOFT=light?0xff475569:0xffaec2d8;
    AQUA=accC!=0?accC:0xff6ddbf0;
    BUBBLE_OUT=outC!=0?outC:0xff7c4dff;
    BUBBLE_IN=inC!=0?inC:(light?0xffe2e8f0:0xff2b2d31);
  }
  void applyTheme(){
    computePalette(p.getInt("themeBrightness",8),p.getInt("themeBg",0),p.getInt("themeOut",0xff7c4dff),p.getInt("themeIn",0xff2b2d31),p.getInt("themeAccent",0xff6ddbf0));
    getWindow().setStatusBarColor(BG);
    getWindow().setNavigationBarColor(BG);
    if(root!=null)root.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,new int[]{BG,BG2,BG3}));
  }
  static String avatarFileName(String key){
    return "avatar_"+Math.abs(key.hashCode())+".jpg";
  }
  void pickAvatar(String key){
    avatarTarget=key;
    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*"),56);
  }
  void clearAvatar(String key){
    try{MediaFiles.file(this,avatarFileName(key)).delete();}catch(Exception ignored){}
    avatarCache.remove(key);
  }
  static Bitmap circleCrop(Bitmap src,int px){
    Bitmap out=Bitmap.createBitmap(px,px,Bitmap.Config.ARGB_8888);
    Canvas cv=new Canvas(out);
    Paint pt=new Paint(Paint.ANTI_ALIAS_FLAG);
    float r=px/2f;
    cv.drawCircle(r,r,r,pt);
    pt.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.SRC_IN));
    int s=Math.min(src.getWidth(),src.getHeight());
    Rect sr=new Rect((src.getWidth()-s)/2,(src.getHeight()-s)/2,(src.getWidth()+s)/2,(src.getHeight()+s)/2);
    cv.drawBitmap(src,sr,new Rect(0,0,px,px),pt);
    return out;
  }
  static Bitmap initialsAvatar(String labelText,int px){
    String clean=labelText.replaceAll("[^A-Za-z0-9 ]","").trim();
    String[] parts=clean.split("\\s+");
    String init="";
    if(parts.length>=2&&!parts[0].isEmpty()&&!parts[1].isEmpty())init=(""+parts[0].charAt(0)+parts[1].charAt(0)).toUpperCase(Locale.US);
    else if(!clean.isEmpty())init=clean.substring(0,Math.min(2,clean.length())).toUpperCase(Locale.US);
    else init="#";
    int[] pal={0xff0284c7,0xff7c3aed,0xff059669,0xffd97706,0xffdb2777,0xff4f46e5,0xff0d9488};
    int bg=pal[Math.abs(labelText.hashCode())%pal.length];
    Bitmap out=Bitmap.createBitmap(px,px,Bitmap.Config.ARGB_8888);
    Canvas cv=new Canvas(out);
    Paint pt=new Paint(Paint.ANTI_ALIAS_FLAG);
    pt.setColor(bg);cv.drawCircle(px/2f,px/2f,px/2f,pt);
    pt.setColor(Color.WHITE);pt.setTextAlign(Paint.Align.CENTER);pt.setTypeface(Typeface.DEFAULT_BOLD);
    pt.setTextSize(px*0.40f);
    Paint.FontMetrics fm=pt.getFontMetrics();
    cv.drawText(init,px/2f,px/2f-(fm.ascent+fm.descent)/2f,pt);
    return out;
  }
  ImageView avatarView(String key,String displayName,int dpSize){
    int px=dp(dpSize);
    ImageView iv=new ImageView(this);
    LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(px,px);
    lp.setMargins(dp(2),dp(2),dp(8),dp(2));
    iv.setLayoutParams(lp);
    iv.setScaleType(ImageView.ScaleType.CENTER_CROP);
    iv.setTag(key);
    Bitmap cached=key.isEmpty()?null:avatarCache.get(key);
    if(cached!=null){iv.setImageBitmap(cached);return iv;}
    iv.setImageBitmap(initialsAvatar(displayName,px));
    if(key.isEmpty())return iv;
    final Context app=getApplicationContext();
    io.execute(()->{
      Bitmap loaded=null;
      try{
        java.io.File cf=MediaFiles.file(app,avatarFileName(key));
        if(cf.exists()&&cf.length()>0){
          Bitmap raw=BitmapFactory.decodeFile(cf.getAbsolutePath());
          if(raw!=null)loaded=circleCrop(raw,px);
        }
        if(loaded==null&&app.checkSelfPermission("android.permission.READ_CONTACTS")==0&&!key.startsWith("group:")){
          try(android.database.Cursor cur=app.getContentResolver().query(
              Uri.withAppendedPath(ContactsContract.PhoneLookup.CONTENT_FILTER_URI,Uri.encode(key)),
              new String[]{ContactsContract.PhoneLookup.PHOTO_THUMBNAIL_URI,ContactsContract.PhoneLookup.PHOTO_URI},null,null,null)){
            if(cur!=null&&cur.moveToFirst()){
              String pu=cur.getString(0);if(pu==null||pu.isEmpty())pu=cur.getString(1);
              if(pu!=null&&!pu.isEmpty()){
                try(java.io.InputStream is=app.getContentResolver().openInputStream(Uri.parse(pu))){
                  if(is!=null){
                    Bitmap raw=BitmapFactory.decodeStream(is);
                    if(raw!=null)loaded=circleCrop(raw,px);
                  }
                }
              }
            }
          }
        }
      }catch(Exception ignored){}
      Bitmap finalBm=loaded!=null?loaded:initialsAvatar(displayName,px);
      avatarCache.put(key,finalBm);
      if(loaded!=null)iv.post(()->{if(key.equals(iv.getTag()))iv.setImageBitmap(finalBm);});
    });
    return iv;
  }
  static final int[] tint = {0xff97ccff, 0xffedc487, 0xffb9afff, 0xff83e4c1, 0xffffa6a5};
  LinearLayout root;
  String pw="",textAction="",textOut="";
  // Automation knowledge files and packages: the user picks the file, Rust reads the text.
  android.media.MediaRecorder voiceRec;
  String voiceFile="";
  android.media.MediaPlayer audioPlayer;
  void pickDoc(String action){
    textAction=action;
    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
      .putExtra(Intent.EXTRA_MIME_TYPES,new String[]{"application/pdf","application/vnd.openxmlformats-officedocument.wordprocessingml.document","text/*","application/json","text/csv","text/markdown","*/*"}),52);
  }
  void attachAny(){
    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"),47);
  }
  void pickContactForChat(){
    startActivityForResult(new Intent(Intent.ACTION_PICK,ContactsContract.CommonDataKinds.Phone.CONTENT_URI),53);
  }
  void recordVoice()throws Exception{
    if(voiceRec!=null){
      try{voiceRec.stop();voiceRec.release();}catch(Exception ignored){}
      voiceRec=null;
      String f=voiceFile;voiceFile="";
      if(!f.isEmpty()){
        p.edit().putString("attachFile",f).putString("attachType","audio/mp4").putString("attachName","voice-note.m4a").apply();
        toast("Voice note attached");
        show();
      }
      return;
    }
    if(checkSelfPermission(android.Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED){
      requestPermissions(new String[]{android.Manifest.permission.RECORD_AUDIO},54);
      toast("Allow microphone permission, then tap Record voice note again");
      return;
    }
    voiceFile=System.currentTimeMillis()+".m4a";
    java.io.File out=MediaFiles.file(this,voiceFile);
    voiceRec=new android.media.MediaRecorder();
    voiceRec.setAudioSource(android.media.MediaRecorder.AudioSource.MIC);
    voiceRec.setOutputFormat(android.media.MediaRecorder.OutputFormat.MPEG_4);
    voiceRec.setAudioEncoder(android.media.MediaRecorder.AudioEncoder.AAC);
    voiceRec.setOutputFile(out.getAbsolutePath());
    voiceRec.prepare();
    voiceRec.start();
    toast("Recording voice note… tap Record voice note again to attach");
  }
  void playAudio(String file){
    try{
      if(audioPlayer!=null){audioPlayer.stop();audioPlayer.release();audioPlayer=null;toast("Stopped");return;}
      java.io.File f=MediaFiles.file(this,file);
      if(!f.exists()){toast("Audio file unavailable");return;}
      audioPlayer=new android.media.MediaPlayer();
      audioPlayer.setDataSource(f.getAbsolutePath());
      audioPlayer.setOnCompletionListener(mp->{mp.release();audioPlayer=null;});
      audioPlayer.prepare();
      audioPlayer.start();
      toast("Playing voice note");
    }catch(Exception e){toast("Could not play audio: "+e.getMessage());}
  }
  void pickText(String action){
    textAction=action;
    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
      .putExtra(Intent.EXTRA_MIME_TYPES,new String[]{"text/*","application/json","text/csv","text/markdown","text/comma-separated-values"}),48);
  }
  void saveText(String name,String text){
    textOut=text;
    startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(name.endsWith(".txt")?"text/plain":"application/json").putExtra(Intent.EXTRA_TITLE,name),49);
  }
  String displayName(Uri uri){
    try(android.database.Cursor q=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){
      if(q!=null&&q.moveToFirst()&&q.getString(0)!=null)return q.getString(0);
    }
    return uri.getLastPathSegment();
  }
  boolean active;
  JSONObject state=j();
  private native String dispatch(String packet);

  interface Task {
    void run() throws Exception;
  }

  interface Job {
    String run() throws Exception;
  }

  void safe(Task t) {
    try {
      t.run();
    } catch (Exception e) {
      toast(e.getMessage());
    }
  }

  void toast(String msg) {
    Toast.makeText(this, msg == null ? "Unavailable" : msg, Toast.LENGTH_LONG).show();
  }

  void background(Job job) {
    toast("Working…");
    io.execute(
        () -> {
          try {
            String msg = job.run();
            runOnUiThread(
                () -> {
                  if (!isDestroyed()) {
                    show();
                    toast(msg);
                  }
                });
          } catch (Exception e) {
            error(this, e);
            runOnUiThread(() -> toast(e.toString()));
          }
        });
  }

  int dp(int x) {
    return Math.round(x * getResources().getDisplayMetrics().density);
  }

  LinearLayout box(boolean horizontal) {
    LinearLayout l = new LinearLayout(this);
    l.setOrientation(horizontal ? 0 : 1);
    l.setGravity(horizontal ? Gravity.CENTER_VERTICAL : Gravity.START);
    return l;
  }

  GradientDrawable surface(int fill, int radius) {
    GradientDrawable d = new GradientDrawable();
    d.setCornerRadius(dp(radius));
    d.setColor(fill);
    d.setStroke(dp(1), fill == AQUA ? AQUA : EDGE);
    return d;
  }

  TextView label(String t, int size, int color) {
    TextView v = new TextView(this);
    v.setText(t);
    v.setTextSize(size);
    v.setTextColor(color);
    v.setPadding(dp(8), dp(5), dp(8), dp(5));
    v.setLineSpacing(dp(2), 1);
    return v;
  }

  TextView button(String name, boolean chosen, Task fn) {
    TextView b = label(name, 14, chosen ? BG : INK);
    b.setTypeface(Typeface.DEFAULT_BOLD);
    b.setMinHeight(dp(46));
    b.setGravity(Gravity.CENTER);
    b.setBackground(
        new RippleDrawable(
            android.content.res.ColorStateList.valueOf(0x446ddbf0),
            surface(chosen ? AQUA : CARD, 22),
            null));
    b.setOnClickListener(v -> safe(fn));
    b.setFocusable(true);
    return b;
  }

  ImageButton iconButton(String name, String description, Task fn) {
    ImageButton b = new ImageButton(this);
    b.setImageResource(getResources().getIdentifier(name, "drawable", getPackageName()));
    b.setContentDescription(description);
    b.setTooltipText(description);
    b.setColorFilter(INK);
    b.setPadding(dp(12), dp(12), dp(12), dp(12));
    b.setBackground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x446ddbf0),
        null, surface(Color.WHITE, 24)));
    b.setOnClickListener(v -> safe(fn));
    return b;
  }

  void divider(LinearLayout parent) {
    View line = new View(this);
    line.setBackgroundColor(EDGE);
    parent.addView(line, new LinearLayout.LayoutParams(-1, dp(1)));
  }

  void weight(LinearLayout parent, View view) {
    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, -2, 1);
    lp.setMargins(dp(2), dp(2), dp(2), dp(2));
    parent.addView(view, lp);
  }

  void add(LinearLayout parent, View view) {
    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
    lp.setMargins(dp(2), dp(3), dp(2), dp(3));
    parent.addView(view, lp);
  }

  EditText field(String hint, String value) {
    EditText e = new EditText(this);
    e.setHint(hint);
    e.setText(value);
    e.setHintTextColor(SOFT);
    e.setTextColor(INK);
    e.setTextSize(16);
    e.setMaxLines(6);
    e.setMinHeight(dp(50));
    e.setBackground(surface(BG, 15));
    e.setPadding(dp(12), dp(10), dp(12), dp(10));
    return e;
  }

  LinearLayout sheet() {
    LinearLayout l = box(false);
    l.setPadding(dp(16), dp(15), dp(16), dp(16));
    l.setBackground(surface(BG, 18));
    return l;
  }

  Dialog popup(String name, LinearLayout l) {
    Dialog d = new Dialog(this);
    privacy(d.getWindow());
    d.requestWindowFeature(Window.FEATURE_NO_TITLE);
    LinearLayout top = box(true);
    TextView title = label(name, 20, INK);
    title.setTypeface(Typeface.DEFAULT_BOLD);
    weight(top, title);
    top.addView(button(" Close ", false, d::dismiss));
    l.addView(top, 0);
    ScrollView sc = new ScrollView(this);
    sc.addView(l);
    d.setContentView(sc);
    d.getWindow().setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
    d.show();
    d.getWindow()
        .setLayout(Math.min(dp(550), getResources().getDisplayMetrics().widthPixels - dp(22)), -2);
    return d;
  }


  // A native dialog owns only its widget handles and Android lifecycle.
  final class Frame {
    Dialog dialog;
    View page;
    boolean closed;
    int generation;
    final Map<String, View> widgets=new HashMap<>();
    final JSONObject form=j();
    JSONObject values() throws Exception {
      JSONObject v=new JSONObject(form.toString());
      for (Map.Entry<String,View> e : widgets.entrySet()) {
        View control=e.getValue();
        if (control instanceof EditText) v.put(e.getKey(),((EditText)control).getText().toString());
        if (control instanceof Switch) v.put(e.getKey(),((Switch)control).isChecked());
        if (control instanceof SeekBar) v.put(e.getKey(),((SeekBar)control).getProgress());
      }
      return v;
    }
    void patch(String id,Object value) throws Exception {
      View v=widgets.get(id);
      if (v instanceof LinearLayout) {
        LinearLayout l=(LinearLayout)v;
        l.removeAllViews();
        render(this,l,(JSONArray)value);
      } else if (v instanceof TextView) ((TextView)v).setText(String.valueOf(value));
      else form.put(id,value);
    }
    void changed() {
      generation++;
      form.remove("_answer");
      View v=widgets.get("output");
      if (v instanceof LinearLayout) ((LinearLayout)v).removeAllViews();
    }
  }
  Frame home=new Frame();
  final ArrayList<Frame> stack=new ArrayList<>();
  Frame top(){return stack.isEmpty()?home:stack.get(stack.size()-1);}
  void event(Frame f,JSONArray act) throws Exception {
    JSONObject packet=j("action",act,"state",state,"fields",f.values(),"prefs",Platform.snapshot(this));
    apply(f,new JSONObject(dispatch(packet.toString())),true);
  }

  void task(Frame f,JSONArray act) throws Exception {
    int request=++f.generation;
    String input=j("action",act,"state",state,"fields",f.values(),"prefs",Platform.snapshot(this)).toString();
    LinearLayout output=(LinearLayout)f.widgets.get("output");
    if(output!=null){output.removeAllViews();add(output,label("Checking…",15,AQUA));}
    else toast("Working…");
    models.execute(()->{
      try {
        JSONObject reply=new JSONObject(dispatch(input));
        runOnUiThread(()->safe(()->{
          if(isDestroyed()||request!=f.generation||f.closed)return;
          if(reply.has("error")&&output!=null)output.removeAllViews();
          apply(f,reply,false);
        }));
      }catch(Exception e){runOnUiThread(()->toast("Could not finish the request"));}
    });
  }

  private String platform(String request) {
    try {return j("value",Platform.call(this,new JSONArray(request))).toString();}
    catch(Exception e) {
      String msg=e.getMessage();
      return j("error",msg!=null&&msg.length()<200?msg:e.getClass().getSimpleName()).toString();
    }
  }

  void apply(Frame f,JSONObject reply,boolean update) throws Exception {
    if(reply.has("error"))throw new Exception(reply.getString("error"));
    if(update){
      state=reply.getJSONObject("state");
      persistActiveSession();
    }
    JSONArray effects=reply.getJSONArray("effects");
    for(int i=0;i<effects.length();i++){
      JSONArray e=effects.getJSONArray(i);
      switch(e.getString(0)){
        case "screen": draw(e);break;
        case "popup":{
          f=new Frame();
          Frame added=f;
          if("dialog".equals(e.optString(3))){
            LinearLayout l=sheet();render(f,l,e.getJSONArray(2));
            f.dialog=popup(e.getString(1),l);
            f.dialog.setOnDismissListener(d->dismiss(added));
          }else{
            LinearLayout l=box(false);l.setPadding(dp(4),dp(8),dp(4),dp(16));render(f,l,e.getJSONArray(2));
            f.page=page(added,e.getString(1),l);
          }
          stack.add(f);
          break;
        }
        case "close":{
          for(int k=e.getInt(1);k>0&&!stack.isEmpty();--k)dismiss(stack.get(stack.size()-1));
          f=top();break;
        }
        case "set":f.patch(e.getString(1),e.get(2));break;
        case "refresh":show();break;
        case "dispatch":event(f,e.getJSONArray(1));break;
        case "task":task(f,e.getJSONArray(1));break;
        case "toast":toast(e.getString(1));break;
        case "scrollBottom":
          scrolls.remove(viewKey());
          if(p!=null)p.edit().remove("activeScroll").remove("activeScrollKey").apply();
          forceBottom=true;
          pendingBottom=true;
          pendingRestore=null;
          break;
        case "toEnd":
          scrolls.remove(viewKey());
          if(p!=null)p.edit().remove("activeScroll").remove("activeScrollKey").apply();
          scrollKey=null;
          list=null;
          forceBottom=true;
          pendingBottom=true;
          pendingRestore=null;
          if(composerField!=null){
            suppressDraftWatch=true;
            try{composerField.setText("");}finally{suppressDraftWatch=false;}
          }
          break;
        case "exit":super.onBackPressed();break;
        default:throw new Exception("Unknown view operation");
      }
    }
  }
  void show(){if(root!=null&&!isDestroyed()) safe(()->event(home,a("main")));}
  // Settings and other screens open as full pages over the list; Back closes the top page,
  // like the system back stack in other messaging apps.
  FrameLayout screen;
  View page(Frame f,String name,LinearLayout content){
    LinearLayout pg=box(false);
    pg.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,new int[]{BG,BG2,BG3}));
    insets(pg);
    LinearLayout top=box(true);
    top.addView(iconButton("back","Back",()->dismiss(f)));
    weight(top,single(name,21,INK,true));
    add(pg,top);divider(pg);
    ScrollView sc=new ScrollView(this);sc.addView(content);
    pg.addView(sc,new LinearLayout.LayoutParams(-1,0,1));
    pg.setClickable(true);pg.setFocusable(true);
    View under=screen.getChildAt(screen.getChildCount()-1);
    under.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
    screen.addView(pg,new FrameLayout.LayoutParams(-1,-1));
    pg.requestApplyInsets();
    // Like search screens in other apps, a page whose first control is a text box opens typing into it.
    View first=content.getChildCount()>0?content.getChildAt(0):null;
    if(first instanceof EditText&&((EditText)first).getText().length()==0){
      EditText e=(EditText)first;
      e.post(()->{e.requestFocus();getSystemService(android.view.inputmethod.InputMethodManager.class).showSoftInput(e,0);});
    }
    return pg;
  }
  void dismiss(Frame f){
    if(f.closed)return;
    f.closed=true;f.generation++;stack.remove(f);
    if(f.dialog!=null)f.dialog.dismiss();
    if(f.page!=null){
      screen.removeView(f.page);
      screen.getChildAt(screen.getChildCount()-1).setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO);
    }
    getWindow().getDecorView().post(this::pollLive);
  }
  void insets(View v){
    v.setPadding(dp(12),dp(6),dp(12),dp(8));
    if(Build.VERSION.SDK_INT>=35)v.setOnApplyWindowInsetsListener((x,w)->{
      android.graphics.Insets in=w.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()|WindowInsets.Type.ime());
      x.setPadding(in.left+dp(12),in.top+dp(6),in.right+dp(12),in.bottom+dp(8));
      return w;
    });
  }
  // Status lines update when the app reports a change, not on a timer.
  final ArrayList<Object[]> lives=new ArrayList<>();
  void pollLive(){
    for(Iterator<Object[]> it=lives.iterator();it.hasNext();){
      Object[] l=it.next();Frame f=(Frame)l[0];TextView t=(TextView)l[1];
      if(f.closed||(f!=home&&!stack.contains(f))){it.remove();continue;}
      if(active&&f==top()&&t.isAttachedToWindow())safe(()->event(f,(JSONArray)l[2]));
    }
  }
  // Virtualized list: rows are built from the screen's nodes only while they are on screen.
  final class Rows extends BaseAdapter{
    JSONArray items=new JSONArray();Frame f;
    public int getCount(){return items.length();}
    public Object getItem(int i){return items.opt(i);}
    public long getItemId(int i){return i;}
    public boolean isEnabled(int i){return false;}
    public View getView(int i,View old,ViewGroup parent){
      LinearLayout cell=box(false);
      try{add(cell,node(f,items.getJSONArray(i)));}catch(Exception e){add(cell,label(String.valueOf(e.getMessage()),12,SOFT));}
      return cell;
    }
  }
  ListView list;Rows rows;
  // Keep the editor attached while it expands. Moving it between parents on
  // the first keystroke interrupts Android input composition and dictation.
  final class ComposeBar extends FrameLayout {
    final EditText input;
    final LinearLayout tools;
    final boolean expanded;
    final int target=dp(48);
    boolean stacked;

    ComposeBar(EditText editor,LinearLayout toolbar,boolean expanded){
      super(Panel.this);
      this.expanded=expanded;
      input=editor;tools=toolbar;
      addView(tools);addView(input);
      input.setOnFocusChangeListener((v,focused)->requestLayout());
    }
    @Override protected void onMeasure(int widthSpec,int heightSpec){
      int width=MeasureSpec.getSize(widthSpec);
      int room=MeasureSpec.getMode(heightSpec)==MeasureSpec.UNSPECIFIED
          ? getResources().getDisplayMetrics().heightPixels : MeasureSpec.getSize(heightSpec);
      stacked=expanded||input.hasFocus()||input.length()>0||
          width-4*target<input.getPaint().measureText(input.getHint().toString())+dp(12);
      tools.measure(MeasureSpec.makeMeasureSpec(width,MeasureSpec.EXACTLY),
          MeasureSpec.makeMeasureSpec(target,MeasureSpec.EXACTLY));
      int inset=stacked?dp(12):0;
      if(input.getPaddingLeft()!=inset)input.setPadding(inset,dp(9),inset,dp(9));
      // Leave room for the conversation even with the keyboard raised.
      int cap=stacked?Math.max(target,(room-target)/2):target;
      input.measure(MeasureSpec.makeMeasureSpec(stacked?width:Math.max(0,width-4*target),MeasureSpec.EXACTLY),
          MeasureSpec.makeMeasureSpec(cap,MeasureSpec.AT_MOST));
      setMeasuredDimension(width,resolveSize(target+(stacked?input.getMeasuredHeight():0),heightSpec));
    }
    @Override protected void onLayout(boolean changed,int l,int t,int r,int b){
      int top=stacked?input.getMeasuredHeight():0;
      tools.layout(0,top,r-l,top+target);
      int left=stacked?0:(getLayoutDirection()==LAYOUT_DIRECTION_RTL?3*target:target);
      int y=stacked?0:(target-input.getMeasuredHeight())/2;
      input.layout(left,y,left+input.getMeasuredWidth(),y+input.getMeasuredHeight());
    }
  }

  EditText composerField;String composerKey,composerThread;
  boolean suppressDraftWatch;
  // Debounced composer draft save; cancelled on Send so sent text is never written back as a draft.
  Runnable pendingDraft;int draftGen;String draftPendingText,draftPendingThread;
  String restoredDraftThread,restoredDraftText;
  int restoredDraftSelStart=-1,restoredDraftSelEnd=-1;
  Dialog activeMediaDialog;
  VideoView activeVideoView;
  boolean videoWasPlaying;
  static java.lang.ref.WeakReference<Notice> liveNotice;
  // Voice typing: the phone's own speech recognizer, offline when the phone supports it.
  void attach(){
    Intent i=new Intent(Intent.ACTION_GET_CONTENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE)
      .putExtra(Intent.EXTRA_MIME_TYPES,new String[]{"image/*","video/*","audio/*"});
    try{startActivityForResult(i,47);}catch(ActivityNotFoundException e){toast("No file picker on this phone");}
  }
  // Carriers commonly cap MMS near 1 MB, so photos are resized and recompressed like other messaging apps.
  void attached(Uri u)throws Exception{
    String type=getContentResolver().getType(u);if(type==null)type="application/octet-stream";
    String name="attachment";
    try(android.database.Cursor q=getContentResolver().query(u,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){
      if(q!=null&&q.moveToFirst()&&!q.isNull(0))name=q.getString(0);
    }
    byte[] data;
    try(java.io.InputStream in=getContentResolver().openInputStream(u)){
      java.io.ByteArrayOutputStream all=new java.io.ByteArrayOutputStream();byte[] buf=new byte[65536];int n;
      while((n=in.read(buf))>0){all.write(buf,0,n);if(all.size()>33554432)throw new Exception("File is too large");}
      data=all.toByteArray();
    }
    if(type.startsWith("image/")&&!type.equals("image/gif")&&data.length>300000){
      android.graphics.BitmapFactory.Options o=new android.graphics.BitmapFactory.Options();o.inJustDecodeBounds=true;
      android.graphics.BitmapFactory.decodeByteArray(data,0,data.length,o);
      o.inSampleSize=1;while(Math.max(o.outWidth,o.outHeight)/o.inSampleSize>1600)o.inSampleSize*=2;o.inJustDecodeBounds=false;
      android.graphics.Bitmap bm=android.graphics.BitmapFactory.decodeByteArray(data,0,data.length,o);
      if(bm==null)throw new Exception("Could not read that picture");
      for(int q=85;;q-=15){
        java.io.ByteArrayOutputStream out=new java.io.ByteArrayOutputStream();bm.compress(android.graphics.Bitmap.CompressFormat.JPEG,q,out);
        data=out.toByteArray();if(data.length<=300000||q<=25)break;
      }
      type="image/jpeg";
    }
    if(data.length>5_000_000)throw new Exception("That file is over the 5 MB limit");
    if(data.length>1_000_000)toast("Attached ("+(data.length/1024)+" KB — larger than typical 1 MB carrier MMS limit)");
    String file=System.currentTimeMillis()+".att";
    try(java.io.FileOutputStream out=new java.io.FileOutputStream(MediaFiles.file(this,file))){out.write(data);}
    p.edit().putString("attachFile",file).putString("attachType",type).putString("attachName",name).apply();
    show();
  }
  String cameraFile="";
  void takePhoto(){
    try{
      cameraFile=System.currentTimeMillis()+".jpg";
      Intent i=new Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE)
        .putExtra(android.provider.MediaStore.EXTRA_OUTPUT,MediaFiles.uri(this,cameraFile))
        .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION|Intent.FLAG_GRANT_READ_URI_PERMISSION);
      startActivityForResult(i,55);
    }catch(Exception e){toast("Camera unavailable: "+e.getMessage());}
  }
  static String extForMime(String mime){
    if(mime==null)return "att";
    String m=mime.toLowerCase(Locale.US);
    if(m.contains("jpeg")||m.contains("jpg"))return "jpg";
    if(m.contains("png"))return "png";
    if(m.contains("webp"))return "webp";
    if(m.contains("gif"))return "gif";
    if(m.contains("heic"))return "heic";
    if(m.contains("heif"))return "heif";
    if(m.contains("bmp"))return "bmp";
    if(m.contains("3gp"))return "3gp";
    if(m.contains("webm"))return "webm";
    if(m.contains("quicktime")||m.contains("mov"))return "mov";
    if(m.contains("matroska")||m.contains("mkv"))return "mkv";
    if(m.contains("m4v"))return "m4v";
    if(m.contains("mp4")&&m.startsWith("audio"))return "m4a";
    if(m.contains("mp4"))return "mp4";
    if(m.contains("mpeg")||m.contains("mp3"))return "mp3";
    if(m.contains("ogg"))return "ogg";
    if(m.contains("wav"))return "wav";
    if(m.contains("aac"))return "aac";
    if(m.contains("amr"))return "amr";
    if(m.contains("pdf"))return "pdf";
    if(m.contains("wordprocessingml"))return "docx";
    if(m.contains("text/plain"))return "txt";
    return "att";
  }
  static boolean endsWithAny(String value,String[] exts){
    if(value==null||value.isEmpty())return false;
    String low=value.trim().toLowerCase(Locale.US);
    for(String ext:exts)if(low.endsWith(ext))return true;
    return false;
  }
  static String attachmentKind(String hint,String mime,String name,String path){
    if("image".equals(hint)||"video".equals(hint)||"audio".equals(hint)||"file".equals(hint))return hint;
    String m=mime==null?"":mime.trim().toLowerCase(Locale.US);
    if(m.startsWith("image/"))return "image";
    if(m.startsWith("video/"))return "video";
    if(m.startsWith("audio/"))return "audio";
    String[] imgs={".jpg",".jpeg",".png",".webp",".gif",".heic",".heif",".bmp"};
    String[] vids={".mp4",".3gp",".3gpp",".webm",".mkv",".mov",".m4v"};
    String[] auds={".m4a",".mp3",".ogg",".wav",".aac",".amr",".opus"};
    if(endsWithAny(name,imgs)||endsWithAny(path,imgs))return "image";
    if(endsWithAny(name,vids)||endsWithAny(path,vids))return "video";
    if(endsWithAny(name,auds)||endsWithAny(path,auds))return "audio";
    return "file";
  }
  static String formatDuration(long ms){
    if(ms<=0)return "";
    long totalSec=(ms+500)/1000;
    long h=totalSec/3600,m=(totalSec%3600)/60,s=totalSec%60;
    if(h>0)return String.format(Locale.US,"%d:%02d:%02d",h,m,s);
    return String.format(Locale.US,"%d:%02d",m,s);
  }
  String resolveAttachmentFileName(String path,String mt)throws Exception{
    if(path==null||path.endsWith(".send")||path.endsWith(".tmp")||path.endsWith(".pdu"))
      throw new java.io.FileNotFoundException("Choose an individual attachment");
    String targetName=path;
    if(path.startsWith("content://")||path.startsWith("part")){
      Uri src=path.startsWith("content://")?Uri.parse(path):ContentUris.withAppendedId(Uri.parse("content://mms/part"),Long.parseLong(path.substring(4)));
      String cacheName="mms_"+Math.abs(src.toString().hashCode())+"."+extForMime(mt);
      java.io.File out=MediaFiles.file(this,cacheName);
      if(!out.exists()||out.length()==0){
        try(java.io.InputStream in=getContentResolver().openInputStream(src);
            java.io.FileOutputStream fos=new java.io.FileOutputStream(out)){
          if(in==null)throw new java.io.FileNotFoundException("Attachment stream unavailable");
          byte[] buf=new byte[8192];int n;
          while((n=in.read(buf))>0)fos.write(buf,0,n);
        }
      }
      targetName=cacheName;
    }
    return targetName;
  }
  void dismissMediaDialog(){
    if(activeVideoView!=null){
      try{activeVideoView.stopPlayback();}catch(Exception ignored){}
      activeVideoView=null;
    }
    if(activeMediaDialog!=null){
      Dialog d=activeMediaDialog;activeMediaDialog=null;
      try{if(d.isShowing())d.dismiss();}catch(Exception ignored){}
    }
  }
  TextView mediaCloseButton(Dialog d){
    TextView close=label("\u00d7",24,Color.WHITE);
    close.setTypeface(Typeface.DEFAULT_BOLD);
    close.setGravity(Gravity.CENTER);
    close.setContentDescription("Close");
    GradientDrawable bg=new GradientDrawable();
    bg.setShape(GradientDrawable.OVAL);
    bg.setColor(0x99000000);
    bg.setStroke(dp(1),0x66ffffff);
    close.setBackground(bg);
    close.setOnClickListener(v->d.dismiss());
    return close;
  }
  void applyMediaInsets(View container,View closeBtn){
    FrameLayout.LayoutParams clp=new FrameLayout.LayoutParams(dp(44),dp(44),Gravity.TOP|Gravity.END);
    clp.setMargins(dp(12),dp(16),dp(16),dp(12));
    closeBtn.setLayoutParams(clp);
    if(Build.VERSION.SDK_INT>=30){
      container.setOnApplyWindowInsetsListener((v,w)->{
        android.graphics.Insets in=w.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout());
        FrameLayout.LayoutParams lp=(FrameLayout.LayoutParams)closeBtn.getLayoutParams();
        lp.topMargin=in.top+dp(12);
        lp.rightMargin=in.right+dp(14);
        closeBtn.setLayoutParams(lp);
        return w;
      });
    }
  }
  // Pinch-to-zoom and double-tap zoom for full-screen enlarged pictures.
  final class ZoomImageView extends ImageView {
    final Matrix mx=new Matrix();
    final float[] mv=new float[9];
    float scale=1f,baseScale=1f,lastX,lastY;
    boolean dragging,zoomEnabled=true;
    final ScaleGestureDetector pinch;
    final GestureDetector taps;
    ZoomImageView(){
      super(Panel.this);
      setScaleType(ScaleType.FIT_CENTER);
      pinch=new ScaleGestureDetector(Panel.this,new ScaleGestureDetector.SimpleOnScaleGestureListener(){
        public boolean onScale(ScaleGestureDetector d){
          if(!zoomEnabled||getDrawable()==null)return false;
          ensureMatrix();
          float next=Math.max(1f,Math.min(5f,scale*d.getScaleFactor()));
          float factor=next/scale;
          scale=next;
          mx.postScale(factor,factor,d.getFocusX(),d.getFocusY());
          clampMatrix();
          setImageMatrix(mx);
          return true;
        }
      });
      taps=new GestureDetector(Panel.this,new GestureDetector.SimpleOnGestureListener(){
        public boolean onDoubleTap(MotionEvent e){
          if(!zoomEnabled||getDrawable()==null)return false;
          if(scale>1.05f){resetFit();}
          else{
            ensureMatrix();
            scale=2.5f;
            mx.postScale(2.5f,2.5f,e.getX(),e.getY());
            clampMatrix();
            setImageMatrix(mx);
          }
          return true;
        }
      });
    }
    void setZoomEnabled(boolean enabled){
      zoomEnabled=enabled;
      if(!enabled){scale=1f;setScaleType(ScaleType.FIT_CENTER);}
    }
    void resetFit(){
      scale=1f;
      setScaleType(ScaleType.FIT_CENTER);
    }
    void ensureMatrix(){
      if(getScaleType()==ScaleType.MATRIX)return;
      Drawable dr=getDrawable();
      if(dr==null)return;
      int dw=dr.getIntrinsicWidth(),dh=dr.getIntrinsicHeight();
      int vw=getWidth(),vh=getHeight();
      if(dw<=0||dh<=0||vw<=0||vh<=0)return;
      baseScale=Math.min((float)vw/dw,(float)vh/dh);
      mx.reset();
      mx.postScale(baseScale,baseScale);
      mx.postTranslate((vw-dw*baseScale)/2f,(vh-dh*baseScale)/2f);
      scale=1f;
      setScaleType(ScaleType.MATRIX);
      setImageMatrix(mx);
    }
    void clampMatrix(){
      Drawable dr=getDrawable();
      if(dr==null)return;
      int dw=dr.getIntrinsicWidth(),dh=dr.getIntrinsicHeight();
      int vw=getWidth(),vh=getHeight();
      mx.getValues(mv);
      float curW=dw*mv[Matrix.MSCALE_X],curH=dh*mv[Matrix.MSCALE_Y];
      float tx=mv[Matrix.MTRANS_X],ty=mv[Matrix.MTRANS_Y];
      float dx=curW<=vw?(vw-curW)/2f-tx:(tx>0?-tx:(tx+curW<vw?vw-(tx+curW):0));
      float dy=curH<=vh?(vh-curH)/2f-ty:(ty>0?-ty:(ty+curH<vh?vh-(ty+curH):0));
      mx.postTranslate(dx,dy);
    }
    public boolean onTouchEvent(MotionEvent ev){
      if(!zoomEnabled)return super.onTouchEvent(ev);
      pinch.onTouchEvent(ev);
      taps.onTouchEvent(ev);
      int act=ev.getActionMasked();
      if(act==MotionEvent.ACTION_DOWN){lastX=ev.getX();lastY=ev.getY();dragging=scale>1.05f;}
      else if(act==MotionEvent.ACTION_MOVE&&dragging&&!pinch.isInProgress()&&scale>1.05f){
        mx.postTranslate(ev.getX()-lastX,ev.getY()-lastY);
        clampMatrix();
        setImageMatrix(mx);
        lastX=ev.getX();lastY=ev.getY();
      }else if(act==MotionEvent.ACTION_UP||act==MotionEvent.ACTION_CANCEL||act==MotionEvent.ACTION_POINTER_UP){
        dragging=false;
        if(scale<=1.01f)resetFit();
      }
      return true;
    }
  }
  void openExternallyDirect(String targetName,String mt){
    try{
      Uri u=MediaFiles.uri(this,targetName);
      Intent v=new Intent(Intent.ACTION_VIEW).setDataAndType(u,mt).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
      startActivity(v);
    }catch(ActivityNotFoundException e){toast("No app installed to open this attachment ("+mt+").");}
    catch(Exception e){toast("Could not open attachment: "+e.getMessage());}
  }
  // One-tap full-screen picture enlarge directly in place, with EXIF orientation, GIF animation and zoom.
  void showImageViewer(final java.io.File f,final String cacheKey,final String targetName,final String mt){
    dismissMediaDialog();
    final Dialog d=new Dialog(this,android.R.style.Theme_Black_NoTitleBar_Fullscreen);
    privacy(d.getWindow());
    FrameLayout container=new FrameLayout(this);
    container.setBackgroundColor(Color.BLACK);
    final ZoomImageView iv=new ZoomImageView();
    container.addView(iv,new FrameLayout.LayoutParams(-1,-1));
    Bitmap preview=cacheKey!=null?thumbCache.get(cacheKey):null;
    if(preview!=null)iv.setImageBitmap(preview);
    TextView closeBtn=mediaCloseButton(d);
    container.addView(closeBtn);
    applyMediaInsets(container,closeBtn);
    d.setContentView(container);
    if(d.getWindow()!=null){
      d.getWindow().setLayout(-1,-1);
      d.getWindow().setBackgroundDrawable(new ColorDrawable(Color.BLACK));
      d.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
    }
    d.setOnDismissListener(dlg->{
      Drawable cur=iv.getDrawable();
      if(cur instanceof AnimatedImageDrawable)((AnimatedImageDrawable)cur).stop();
      if(activeMediaDialog==d)activeMediaDialog=null;
    });
    activeMediaDialog=d;
    d.show();
    io.execute(()->{
      Drawable decoded=null;
      try{
        ImageDecoder.Source src=ImageDecoder.createSource(f);
        decoded=ImageDecoder.decodeDrawable(src,(decoder,info,source)->{
          int w=info.getSize().getWidth(),h=info.getSize().getHeight();
          int maxEdge=Math.max(w,h);
          if(maxEdge>2048){
            float ratio=2048f/maxEdge;
            decoder.setTargetSize(Math.max(1,Math.round(w*ratio)),Math.max(1,Math.round(h*ratio)));
          }
        });
      }catch(Exception ignored){
        try{
          BitmapFactory.Options o=new BitmapFactory.Options();o.inJustDecodeBounds=true;
          BitmapFactory.decodeFile(f.getAbsolutePath(),o);
          o.inSampleSize=1;
          while(Math.max(o.outWidth,o.outHeight)/o.inSampleSize>2048)o.inSampleSize*=2;
          o.inJustDecodeBounds=false;
          Bitmap bm=BitmapFactory.decodeFile(f.getAbsolutePath(),o);
          if(bm!=null)decoded=new BitmapDrawable(getResources(),bm);
        }catch(Exception ignored2){}
      }
      final Drawable readyDrawable=decoded;
      runOnUiThread(()->{
        if(isDestroyed()||!d.isShowing())return;
        if(readyDrawable!=null){
          boolean anim=readyDrawable instanceof AnimatedImageDrawable;
          iv.setZoomEnabled(!anim);
          iv.resetFit();
          iv.setImageDrawable(readyDrawable);
          if(anim)((AnimatedImageDrawable)readyDrawable).start();
        }else if(preview==null){
          d.dismiss();
          openExternallyDirect(targetName,mt);
        }
      });
    });
  }
  // One-tap full-screen video player that starts playing automatically on every tap.
  void showVideoPlayer(final java.io.File f,final String targetName,final String mt){
    if(audioPlayer!=null){
      try{audioPlayer.stop();audioPlayer.release();}catch(Exception ignored){}
      audioPlayer=null;
    }
    dismissMediaDialog();
    final Dialog d=new Dialog(this,android.R.style.Theme_Black_NoTitleBar_Fullscreen);
    privacy(d.getWindow());
    FrameLayout container=new FrameLayout(this);
    container.setBackgroundColor(Color.BLACK);
    final VideoView vv=new VideoView(this);
    container.addView(vv,new FrameLayout.LayoutParams(-1,-1,Gravity.CENTER));
    final MediaController mc=new MediaController(this);
    mc.setAnchorView(container);
    vv.setMediaController(mc);
    vv.setOnPreparedListener(mp->{
      mp.setLooping(false);
      mp.setScreenOnWhilePlaying(true);
      vv.seekTo(0);
      vv.start();
    });
    vv.setOnErrorListener((mp,what,extra)->{
      d.dismiss();
      openExternallyDirect(targetName,mt);
      return true;
    });
    TextView closeBtn=mediaCloseButton(d);
    container.addView(closeBtn);
    applyMediaInsets(container,closeBtn);
    d.setContentView(container);
    if(d.getWindow()!=null){
      d.getWindow().setLayout(-1,-1);
      d.getWindow().setBackgroundDrawable(new ColorDrawable(Color.BLACK));
      d.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
    }
    d.setOnDismissListener(dlg->{
      try{mc.hide();}catch(Exception ignored){}
      try{vv.stopPlayback();}catch(Exception ignored){}
      if(activeVideoView==vv)activeVideoView=null;
      if(activeMediaDialog==d)activeMediaDialog=null;
    });
    activeMediaDialog=d;
    activeVideoView=vv;
    d.show();
    vv.setVideoPath(f.getAbsolutePath());
    vv.requestFocus();
    vv.start();
  }
  void openAttachment(String path,String mime){
    try{
      String mt=(mime==null||mime.isEmpty())?"*/*":mime;
      String targetName=resolveAttachmentFileName(path,mt);
      java.io.File f=MediaFiles.file(this,targetName);
      if(!f.exists()||f.length()==0){toast("Attachment file is not downloaded on this device yet.");return;}
      String kind=attachmentKind("",mt,targetName,path);
      if("image".equals(kind)){showImageViewer(f,path,targetName,mt);return;}
      if("video".equals(kind)){showVideoPlayer(f,targetName,mt);return;}
      if("audio".equals(kind)){playAudio(targetName);return;}
      openExternallyDirect(targetName,mt);
    }catch(ActivityNotFoundException e){toast("No app installed to open this attachment ("+mime+").");}
    catch(Exception e){toast("Could not open attachment: "+e.getMessage());}
  }
  void permissionCalendar(){
    requestPermissions(new String[]{"android.permission.READ_CALENDAR","android.permission.WRITE_CALENDAR"},47);
  }
  void shareGpsLocation(String thread){
    try{
      if(checkSelfPermission(android.Manifest.permission.ACCESS_COARSE_LOCATION)!=android.content.pm.PackageManager.PERMISSION_GRANTED){
        requestPermissions(new String[]{android.Manifest.permission.ACCESS_COARSE_LOCATION},1);
        toast("Grant location permission, then tap Share GPS location again.");
        return;
      }
      android.location.LocationManager lm=(android.location.LocationManager)getSystemService(LOCATION_SERVICE);
      android.location.Location loc=null;
      if(lm!=null){
        for(String prov:lm.getProviders(true)){
          try{
            android.location.Location l=lm.getLastKnownLocation(prov);
            if(l!=null&&(loc==null||l.getTime()>loc.getTime()))loc=l;
          }catch(Exception ignored){}
        }
      }
      if(loc==null){toast("No GPS fix yet. Use Share location to enter a place.");return;}
      String url=String.format(java.util.Locale.US,"https://maps.google.com/?q=%.6f,%.6f",loc.getLatitude(),loc.getLongitude());
      if(composerField!=null){
        String cur=composerField.getText().toString();
        composerField.setText(cur.isEmpty()?url:cur+"\n"+url);
        composerField.setSelection(composerField.length());
      }
      safe(()->event(top(),a("draftSave",thread,composerField!=null?composerField.getText().toString():url)));
      toast("GPS location added to draft");
    }catch(Exception e){toast("Location error: "+e.getMessage());}
  }
  void listen(){
    Intent i=new Intent(android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
      .putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL,android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
      .putExtra(android.speech.RecognizerIntent.EXTRA_PREFER_OFFLINE,true)
      .putExtra(android.speech.RecognizerIntent.EXTRA_PROMPT,"Speak your message");
    try{startActivityForResult(i,46);}
    catch(ActivityNotFoundException e){toast("Voice typing isn't available on this phone. Use the keyboard's mic.");}
  }
  // Screenshots and screen recording are allowed unless the user turns on the privacy option.
  static void privacy(Window w){
    if(on("privacyScreen"))w.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    else w.clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
  }
  // Scroll positions per list or conversation, so returning to a view lands where the user left it.
  final HashMap<String,int[]> scrolls=new HashMap<>();
  String scrollKey;boolean bottomAnchored;
  JSONArray moreAction;boolean moreAtTop,loadingMore,placed;
  boolean forceBottom,pendingBottom;
  int[] pendingRestore;
  String viewKey(){
    return state.optString("page")+"|"+state.optString("filter")+"|"+state.optString("search")+"|"+state.optString("thread");
  }
  static boolean isAtBottom(ListView lv,int count){
    if(lv==null||count<=0||lv.getChildCount()==0)return false;
    if(lv.getLastVisiblePosition()<count-1)return false;
    View last=lv.getChildAt(lv.getChildCount()-1);
    return last!=null&&last.getBottom()<=lv.getHeight()-lv.getPaddingBottom()+4;
  }
  // Scroll placement decision for draw(): never reads bogus (0, -1) positions before first layout.
  // Returns {mode, position, top}: mode 0=none, 1=bottom, 2=fromTop.
  static int[] chooseScroll(
      boolean thread,
      boolean same,
      boolean ready,
      boolean forceBottom,
      boolean atEnd,
      int oldCount,
      int newCount,
      int keepFirst,
      int keepTop,
      int[] saved,
      boolean pendingBottom,
      int[] pendingRestore){
    if(newCount<=0)return new int[]{0,0,0};
    if(forceBottom&&thread)return new int[]{1,newCount-1,0};
    if(ready){
      if(thread&&atEnd)return new int[]{1,newCount-1,0};
      if(thread){
        int pos=Math.max(0,Math.min(newCount-1,newCount-(oldCount-keepFirst)));
        return new int[]{2,pos,keepTop};
      }
      int pos=Math.min(keepFirst,newCount-1);
      return new int[]{2,pos,keepTop};
    }
    if(same){
      if(pendingRestore!=null&&!(thread&&pendingRestore.length>2&&pendingRestore[2]==1)){
        int pos=Math.max(0,Math.min(newCount-1,thread?newCount-pendingRestore[0]:pendingRestore[0]));
        return new int[]{2,pos,pendingRestore[1]};
      }
      if(thread||pendingBottom)return new int[]{1,newCount-1,0};
      return new int[]{0,0,0};
    }
    if(saved!=null){
      if(thread&&saved.length>2&&saved[2]==1)return new int[]{1,newCount-1,0};
      int pos=Math.max(0,Math.min(newCount-1,thread?newCount-saved[0]:saved[0]));
      return new int[]{2,pos,saved[1]};
    }
    if(thread)return new int[]{1,newCount-1,0};
    return new int[]{0,0,0};
  }
  static String encodeScrolls(Map<String,int[]> map){
    JSONObject out=new JSONObject();
    for(Map.Entry<String,int[]> e:map.entrySet()){
      int[] v=e.getValue();
      if(v==null||v.length<2)continue;
      try{
        JSONArray arr=new JSONArray().put(v[0]).put(v[1]);
        if(v.length>2)arr.put(v[2]);
        out.put(e.getKey(),arr);
      }catch(Exception ignored){}
    }
    return out.toString();
  }
  static void decodeScrolls(String raw,Map<String,int[]> into){
    if(raw==null||raw.isEmpty())return;
    try{
      JSONObject obj=new JSONObject(raw);
      for(Iterator<String> it=obj.keys();it.hasNext();){
        String k=it.next();
        JSONArray arr=obj.optJSONArray(k);
        if(arr!=null&&arr.length()>=2){
          into.put(k,new int[]{arr.optInt(0),arr.optInt(1),arr.optInt(2,0)});
        }
      }
    }catch(Exception ignored){}
  }
  void anchorBottom(final ListView lv,int count){
    if(lv==null||count<=0)return;
    lv.setSelection(count-1);
    lv.post(()->{
      if(lv!=list||rows==null||rows.getCount()<=0)return;
      int end=rows.getCount()-1;
      if(pendingBottom&&!isAtBottom(lv,rows.getCount()))lv.setSelection(end);
    });
  }
  void remember(){
    // A redraw before the last view was placed would save its unscrolled top as the user's position.
    if(list==null||scrollKey==null||!placed||list.getChildCount()==0)return;
    int first=list.getFirstVisiblePosition();View c=list.getChildAt(0);
    int atEnd=(bottomAnchored&&isAtBottom(list,rows.getCount()))?1:0;
    scrolls.put(scrollKey,new int[]{bottomAnchored?rows.getCount()-first:first,c==null?0:c.getTop(),atEnd});
  }
  void draw(JSONArray e)throws Exception {
    Frame next=new Frame();
    LinearLayout header=box(true),contents=box(false);
    JSONArray h=e.getJSONArray(1),icons=h.getJSONArray(2);
    String hdrThread=h.optString(3,"");
    for(int i=0;i<icons.length();i++){
      if(i==1){
        if(!hdrThread.isEmpty()){
          ImageView av=avatarView(hdrThread,h.getString(1),36);
          av.setOnClickListener(vw->safe(()->pickAvatar(hdrThread)));
          header.addView(av);
        }
        weight(header,single(h.getString(1),21,INK,true));
      }
      JSONArray icon=icons.getJSONArray(i);
      header.addView(iconButton(icon.getString(0),icon.getString(1),()->event(next,icon.getJSONArray(2))));
    }
    remember();
    // Lists keep their place; a conversation reopens at its newest message when left explicitly.
    if(scrollKey!=null&&!scrollKey.endsWith("|")&&!scrollKey.equals(viewKey()))scrolls.remove(scrollKey);
    moreAction=null;loadingMore=false;
    privacy(getWindow());
    JSONArray items=e.getJSONArray(2);
    for(int i=0;i<items.length();i++){
      JSONArray n=items.getJSONArray(i);
      if("more".equals(n.optString(0))){moreAction=n.getJSONArray(1);moreAtTop="top".equals(n.optString(2));}
    }
    String key=viewKey();boolean thread=!state.optString("thread").isEmpty();
    if(!thread){
      composerField=null;composerKey=null;composerThread=null;
    }
    boolean same=list!=null&&key.equals(scrollKey);
    if(!same){
      list=new ListView(this);rows=new Rows();
      list.setDivider(null);list.setSelector(new ColorDrawable(Color.TRANSPARENT));
      list.setStackFromBottom(thread);list.setClipToPadding(false);
      list.setTranscriptMode(thread?AbsListView.TRANSCRIPT_MODE_NORMAL:AbsListView.TRANSCRIPT_MODE_DISABLED);
      ListView lv=list;
      list.setOnScrollListener(new AbsListView.OnScrollListener(){
        public void onScrollStateChanged(AbsListView v,int st){}
        public void onScroll(AbsListView v,int first,int visible,int total){
          if(moreAction==null||loadingMore||!placed||lv!=list||total==0)return;
          boolean edge=moreAtTop?first<=2:first+visible>=total-4;
          if(edge){loadingMore=true;getWindow().getDecorView().post(()->safe(()->event(home,moreAction)));}
        }
      });
    }
    boolean ready=same&&placed&&list.getChildCount()>0;
    int[] saved=same?null:scrolls.get(key);
    int keepFirst=ready?list.getFirstVisiblePosition():0;
    View c0=ready?list.getChildAt(0):null;int keepTop=c0==null?0:c0.getTop();
    boolean atEnd=ready&&isAtBottom(list,rows.getCount());
    int oldCount=rows.getCount();
    int[] plan=chooseScroll(thread,same,ready,forceBottom,atEnd,oldCount,items.length(),keepFirst,keepTop,saved,pendingBottom,pendingRestore);
    if(forceBottom&&thread)scrolls.remove(key);
    forceBottom=false;
    rows.f=next;rows.items=items;
    if(same)rows.notifyDataSetChanged();else list.setAdapter(rows);
    final ListView lv=list;
    if(plan[0]==1){
      pendingBottom=true;
      pendingRestore=null;
      anchorBottom(lv,items.length());
    }else if(plan[0]==2){
      pendingBottom=false;
      pendingRestore=new int[]{thread?items.length()-plan[1]:plan[1],plan[2],0};
      lv.setSelectionFromTop(plan[1],plan[2]);
    }else{
      pendingBottom=false;
      pendingRestore=null;
    }
    scrollKey=key;bottomAnchored=thread;placed=false;
    lv.post(()->{
      if(lv!=list)return;
      if(lv.getChildCount()>0||rows.getCount()==0){
        if(pendingBottom&&rows.getCount()>0&&!isAtBottom(lv,rows.getCount())){
          lv.setSelection(rows.getCount()-1);
          lv.post(()->{if(lv==list){pendingBottom=false;pendingRestore=null;placed=true;}});
        }else{
          pendingBottom=false;pendingRestore=null;placed=true;
        }
      }else{
        lv.addOnLayoutChangeListener(new View.OnLayoutChangeListener(){
          public void onLayoutChange(View v,int l,int t,int r,int b,int ol,int ot,int or,int ob){
            if(lv!=list){v.removeOnLayoutChangeListener(this);return;}
            if(lv.getChildCount()>0||rows.getCount()==0){
              v.removeOnLayoutChangeListener(this);
              if(pendingBottom&&rows.getCount()>0&&!isAtBottom(lv,rows.getCount())){
                lv.setSelection(rows.getCount()-1);
              }
              lv.post(()->{if(lv==list){pendingBottom=false;pendingRestore=null;placed=true;}});
            }
          }
        });
      }
    });
    boolean refocus=thread&&key.equals(composerKey)&&composerField!=null&&composerField.hasFocus();
    View tabs=node(next,e.getJSONArray(3)),bottom=node(next,e.getJSONArray(4));
    home=next;
    root.removeAllViews();add(root,header);divider(root);
    if(list.getParent()!=null)((ViewGroup)list.getParent()).removeView(list);
    root.addView(list,new LinearLayout.LayoutParams(-1,0,1));
    if(!thread){divider(root);add(root,tabs);}
    add(root,bottom);
    if(refocus&&composerField.isAttachedToWindow())composerField.requestFocus();
  }

  TextView single(String text,int size,int color,boolean bold){
    TextView v=label(text,size,color);
    v.setSingleLine();v.setEllipsize(TextUtils.TruncateAt.END);
    if(bold)v.setTypeface(Typeface.DEFAULT_BOLD);
    return v;
  }

  void render(Frame f,LinearLayout parent,JSONArray children)throws Exception{
    for(int i=0;i<children.length();i++)add(parent,node(f,children.getJSONArray(i)));
  }
  void style(View v,boolean selected){
    ((TextView)v).setTextColor(selected?BG:INK);
    v.setBackground(surface(selected?AQUA:CARD,22));
    v.setSelected(selected);
  }
  View node(Frame f,JSONArray n)throws Exception {
    String type=n.getString(0),name=n.optString(1);
    switch(type){
      case "text":{
        String color=n.getString(3);
        TextView t=label(name,n.getInt(2),color.equals("accent")?AQUA:color.equals("soft")?SOFT:INK);
        if(color.equals("select"))t.setTextIsSelectable(true);
        return t;}
      case "button":case "tab":{
        boolean selected=n.optBoolean(3);
        TextView v=button(name,selected,()->event(f,n.getJSONArray(2)));
        v.setSelected(selected);
        if(type.equals("tab")){v.setTextColor(selected?AQUA:INK);v.setBackground(selected?surface(CARD,14):null);}
        if(!n.optBoolean(4,true)){v.setEnabled(false);v.setAlpha(.4f);}
        return v;}
      case "row":{
        LinearLayout row=box(true);JSONArray nodes=n.getJSONArray(1);
        for(int i=0;i<nodes.length();i++)weight(row,node(f,nodes.getJSONArray(i)));
        return row;}
      case "edit":{
        EditText t=field(n.getString(2),n.getString(3));
        f.widgets.put(name,t);
        switch(n.getString(4)){
          case "secret":
            t.setSingleLine(true);
            t.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
            t.setTransformationMethod(android.text.method.PasswordTransformationMethod.getInstance());
            t.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
            t.setSaveEnabled(false);
            t.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
            break;
          case "single":t.setSingleLine(true);t.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);break;
          case "url":t.setSingleLine(true);t.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);break;
          case "digits":t.setInputType(InputType.TYPE_CLASS_NUMBER);break;
          case "phone":t.setInputType(InputType.TYPE_CLASS_PHONE);break;
          case "locked":t.setEnabled(false);break;
          case "lines":t.setMinLines(4);t.setMaxLines(10);t.setGravity(Gravity.TOP|Gravity.START);break;
        }
        t.addTextChangedListener(new TextWatcher(){
          public void beforeTextChanged(CharSequence s,int a,int b,int c){}
          public void onTextChanged(CharSequence s,int a,int b,int c){}
          public void afterTextChanged(Editable s){f.changed();}
        });
        return t;}
      case "chipbar":{
        HorizontalScrollView hsv=new HorizontalScrollView(this);
        hsv.setHorizontalScrollBarEnabled(false);
        LinearLayout l=box(true);
        l.setPadding(dp(2),dp(2),dp(2),dp(4));
        JSONArray kids=n.getJSONArray(1);
        for(int i=0;i<kids.length();i++){
          View v=node(f,kids.getJSONArray(i));
          v.setPadding(dp(12),dp(6),dp(12),dp(6));
          v.setMinimumHeight(dp(36));
          LinearLayout.LayoutParams clp=new LinearLayout.LayoutParams(-2,-2);
          clp.setMargins(dp(3),dp(2),dp(3),dp(2));
          l.addView(v,clp);
        }
        hsv.addView(l);
        return hsv;}
      case "searchbar":{
        LinearLayout bar=box(true);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackground(surface(CARD,18));
        bar.setPadding(dp(10),dp(2),dp(4),dp(2));
        EditText t=field(n.getString(2),n.optString(3,""));
        t.setBackground(null);
        t.setSingleLine(true);
        t.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);
        JSONArray submit=n.getJSONArray(4);
        t.setOnEditorActionListener((vw,actionId,ev)->{
          if(actionId==android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH
              ||(ev!=null&&ev.getKeyCode()==android.view.KeyEvent.KEYCODE_ENTER&&ev.getAction()==android.view.KeyEvent.ACTION_DOWN)){
            safe(()->event(f,submit));
            return true;
          }
          return false;
        });
        f.widgets.put(name,t);
        weight(bar,t);
        ImageButton go=iconButton("search","Search",()->event(f,submit));
        go.setColorFilter(AQUA);
        bar.addView(go);
        return bar;}
      // A native slider with a live value badge: ["slider", id, title, min, max, value, unit].
      case "slider":{
        LinearLayout l=box(false);
        TextView title=label(n.getString(2),15,INK);
        TextView badge=label("",15,AQUA);
        LinearLayout top=box(true);weight(top,title);top.addView(badge);l.addView(top);
        SeekBar bar=new SeekBar(this);
        String unit=n.optString(6,"");
        bar.setMin(n.getInt(3));bar.setMax(n.getInt(4));bar.setProgress(n.getInt(5));bar.setMinimumHeight(dp(48));
        badge.setText(bar.getProgress()+unit);bar.setContentDescription(n.getString(2));
        bar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
          public void onProgressChanged(SeekBar s,int v,boolean user){badge.setText(v+unit);if(user)f.changed();}
          public void onStartTrackingTouch(SeekBar s){}
          public void onStopTrackingTouch(SeekBar s){}
        });
        l.addView(bar);f.widgets.put(name,bar);
        return l;}
      case "switch":{
        Switch t=new Switch(this);t.setText(n.getString(2));t.setTextColor(INK);
        t.setMinHeight(dp(48));t.setTextSize(16);t.setChecked(n.getBoolean(3));f.widgets.put(name,t);
        if(!n.isNull(4))t.setOnCheckedChangeListener((v,b)->safe(()->event(f,n.getJSONArray(4))));
        return t;}
      case "rule":{
        LinearLayout l=box(true);
        TextView t=button(name,false,()->event(f,n.getJSONArray(2)));
        boolean active=n.getBoolean(3);
        t.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);t.setAlpha(active?1f:.58f);
        weight(l,t);
        Switch sw=new Switch(this);sw.setMinHeight(dp(48));sw.setContentDescription("Enable "+name);sw.setChecked(active);
        sw.setOnCheckedChangeListener((v,b)->safe(()->{
          f.form.put("_checked",b);event(f,n.getJSONArray(4));t.setAlpha(b?1f:.58f);
        }));
        l.addView(sw);return l;}
      case "choose":case "segments":{
        JSONArray names=n.getJSONArray(2);int index=n.getInt(3);f.form.put(name,index);
        if(type.equals("choose")){
          TextView select=button(names.getString(index),false,()->{});
          select.setOnClickListener(v->safe(()->{
            LinearLayout choices=sheet();Dialog d=popup("Choose",choices);
            for(int i=0;i<names.length();i++){
              int idx=i;
              add(choices,button(names.getString(i),i==f.form.optInt(name),()->{
                f.form.put(name,idx);select.setText(names.getString(idx));d.dismiss();
              }));
            }
          }));return select;
        }
        LinearLayout strip=box(true);
        for(int i=0;i<names.length();i++){
          int idx=i;
          TextView choice=button(names.getString(i),index==i,()->{
            f.form.put(name,idx);
            for(int k=0;k<strip.getChildCount();k++)style(strip.getChildAt(k),idx==k);
          });choice.setSelected(i==index);weight(strip,choice);
        }return strip;}
      case "slot":case "focus":{
        LinearLayout l=box(false);f.widgets.put(name,l);
        if(type.equals("focus")){
          render(f,l,n.getJSONArray(3));
          l.getViewTreeObserver().addOnWindowFocusChangeListener(focused->{
            if(focused&&l.isAttachedToWindow())safe(()->event(f,n.getJSONArray(2)));
          });
        }return l;}
      case "live":case "status":{
        boolean live=type.equals("live");
        TextView t=label(n.getString(2),15,AQUA);f.widgets.put(live?"status":name,t);
        if(live){
          lives.add(new Object[]{f,t,n.getJSONArray(1)});
          t.setOnClickListener(v->safe(()->event(f,n.getJSONArray(1))));
          t.post(()->{if(t.isAttachedToWindow()&&f==top())safe(()->event(f,n.getJSONArray(1)));});
        }
        return t;}
      case "date":return label(new Date(n.getLong(1))+"   ·   "+n.getString(2),12,SOFT);
      case "category":return label(name,14,tint[n.getInt(2)]);
      case "colorwheel":{
        int initBright=n.optInt(2,8),initBg=n.optInt(3,0),initOut=n.optInt(4,0xff7c4dff),initIn=n.optInt(5,0xff2b2d31),initAcc=n.optInt(6,0xff6ddbf0);
        final int[] vals={initBright,initBg,initOut,initIn,initAcc};
        final int[] target={0}; // 0=out, 1=in, 2=bg, 3=accent
        LinearLayout wrap=box(false);
        // Live preview box
        LinearLayout prev=box(false);prev.setPadding(dp(12),dp(12),dp(12),dp(12));
        TextView pin=label("Hey! Are we still on for 7?",15,Color.WHITE);pin.setPadding(dp(12),dp(8),dp(12),dp(8));
        TextView pout=label("Yep, see you there!",15,Color.WHITE);pout.setPadding(dp(12),dp(8),dp(12),dp(8));
        LinearLayout.LayoutParams lpin=new LinearLayout.LayoutParams(-2,-2);lpin.gravity=Gravity.START;lpin.setMargins(0,0,0,dp(6));
        LinearLayout.LayoutParams lpout=new LinearLayout.LayoutParams(-2,-2);lpout.gravity=Gravity.END;
        prev.addView(pin,lpin);prev.addView(pout,lpout);
        wrap.addView(prev);
        // Brightness slider
        TextView bLbl=label("Background brightness: "+vals[0]+"%",15,INK);
        wrap.addView(bLbl);
        SeekBar bBar=new SeekBar(this);bBar.setMin(0);bBar.setMax(100);bBar.setProgress(vals[0]);bBar.setMinimumHeight(dp(44));
        wrap.addView(bBar);
        // Target picker
        LinearLayout tabs=box(true);
        String[] tNames={"Outgoing","Incoming","Background","Accent"};
        TextView[] tBtns=new TextView[4];
        ColorWheelView wheel=new ColorWheelView(this);
        SeekBar vBar=new SeekBar(this);vBar.setMin(10);vBar.setMax(100);vBar.setProgress(85);vBar.setMinimumHeight(dp(44));
        Runnable syncForm=()->{
          try{
            f.form.put(name,j("brightness",vals[0],"bg",vals[1],"out",vals[2],"in",vals[3],"accent",vals[4]));
            float t=vals[0]/100f;
            int pbg;
            if(vals[1]!=0){float[] h=new float[3];Color.colorToHSV(vals[1],h);h[2]=0.06f+0.88f*t;pbg=Color.HSVToColor(h);}
            else pbg=t<=0.5f?blend(0xff061321,0xff334155,t*2f):blend(0xff334155,0xfff1f5f9,(t-0.5f)*2f);
            prev.setBackground(surface(pbg,16));
            pin.setBackground(surface(vals[3],18));pin.setTextColor(contrastInk(vals[3]));
            pout.setBackground(surface(vals[2],18));pout.setTextColor(contrastInk(vals[2]));
          }catch(Exception ignored){}
        };
        for(int ti=0;ti<4;ti++){
          final int idx=ti;
          tBtns[ti]=button(tNames[ti],ti==0,()->{
            target[0]=idx;
            for(int k=0;k<4;k++)style(tBtns[k],k==idx);
            int cur=idx==0?vals[2]:idx==1?vals[3]:idx==2?(vals[1]!=0?vals[1]:BG):vals[4];
            wheel.setColor(cur);
            float[] hsv=new float[3];Color.colorToHSV(cur,hsv);
            vBar.setProgress(Math.max(10,(int)(hsv[2]*100)));
          });
          weight(tabs,tBtns[ti]);
        }
        wrap.addView(tabs);
        wheel.setColor(vals[2]);
        LinearLayout.LayoutParams wlp=new LinearLayout.LayoutParams(dp(230),dp(230));
        wlp.gravity=Gravity.CENTER_HORIZONTAL;wlp.setMargins(0,dp(8),0,dp(8));
        wrap.addView(wheel,wlp);
        wrap.addView(label("Color shade / vibrancy",14,SOFT));
        wrap.addView(vBar);
        wheel.setListener((argb,h,s)->{
          if(target[0]==0)vals[2]=argb;
          else if(target[0]==1)vals[3]=argb;
          else if(target[0]==2)vals[1]=argb;
          else vals[4]=argb;
          syncForm.run();
        });
        bBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
          public void onProgressChanged(SeekBar s,int v,boolean u){vals[0]=v;bLbl.setText("Background brightness: "+v+"%");syncForm.run();}
          public void onStartTrackingTouch(SeekBar s){}
          public void onStopTrackingTouch(SeekBar s){}
        });
        vBar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
          public void onProgressChanged(SeekBar s,int v,boolean u){if(u)wheel.setValue(v/100f);}
          public void onStartTrackingTouch(SeekBar s){}
          public void onStopTrackingTouch(SeekBar s){}
        });
        syncForm.run();
        return wrap;}
      case "card":{
        String swipeKey=n.optString(8,"");
        LinearLayout card=box(true),metaCol=box(false),line=box(true);
        card.setGravity(Gravity.CENTER_VERTICAL);
        card.setPadding(dp(8),dp(5),dp(8),dp(5));card.setBackground(surface(CARD,16));
        card.addView(avatarView(swipeKey,name,44));
        weight(line,single(name,16,INK,true));line.addView(label(n.getString(2),13,tint[n.getInt(3)]));
        metaCol.addView(line);metaCol.addView(single(n.getString(4),14,SOFT,false));
        TextView time=single(DateFormat.getDateTimeInstance(3,3).format(new Date(n.getLong(5)))+"   ·   "+n.getString(6),11,SOFT,false);
        time.setPadding(dp(8),0,dp(8),dp(3));metaCol.addView(time);
        weight(card,metaCol);
        card.setFocusable(true);card.setOnClickListener(v->safe(()->event(f,n.getJSONArray(7))));
        if(n.length()>9&&!n.isNull(9))card.setOnLongClickListener(v->{safe(()->event(f,n.getJSONArray(9)));return true;});
        if(swipeKey.isEmpty()||(n.optString(10).isEmpty()&&n.optString(11).isEmpty()))return card;
        FrameLayout tray=new FrameLayout(this);
        TextView hint=single("",13,INK,true);
        hint.setPadding(dp(10),0,dp(10),0);hint.setAlpha(0);
        tray.addView(hint,new FrameLayout.LayoutParams(-1,-1));
        tray.addView(card,new FrameLayout.LayoutParams(-1,-2));
        final int slop=ViewConfiguration.get(this).getScaledTouchSlop();
        card.setOnTouchListener(new View.OnTouchListener(){
          float x,y;
          boolean moving;
          public boolean onTouch(View v,MotionEvent ev){
            float dx=ev.getRawX()-x,dy=ev.getRawY()-y;
            int type=ev.getActionMasked();
            if(type==MotionEvent.ACTION_DOWN){
              x=ev.getRawX();y=ev.getRawY();moving=false;
            }else if(type==MotionEvent.ACTION_MOVE){
              if(!moving&&Math.abs(dx)>slop&&Math.abs(dx)>2*Math.abs(dy)){
                moving=true;v.cancelLongPress();v.setPressed(false);
                v.getParent().requestDisallowInterceptTouchEvent(true);
              }
              if(moving){
                String action=n.optString(dx<0?10:11);
                hint.setText(action);hint.setGravity(Gravity.CENTER_VERTICAL|(dx<0?Gravity.RIGHT:Gravity.LEFT));
                hint.setAlpha(Math.min(1f,Math.abs(dx)/dp(70)));
                v.setTranslationX(action.isEmpty()?0:Math.max(-dp(158),Math.min(dx,dp(158))));
                return true;
              }
            }else if(moving&&(type==MotionEvent.ACTION_UP||type==MotionEvent.ACTION_CANCEL)){
              moving=false;v.setTranslationX(0);hint.setAlpha(0);v.setPressed(false);
              v.getParent().requestDisallowInterceptTouchEvent(false);
              if(type==MotionEvent.ACTION_UP&&Math.abs(dx)>dp(90)&&Math.abs(dx)>2*Math.abs(dy)){
                safe(()->event(f,a("swipeThread",swipeKey,dx<0?"left":"right",n.optString(12))));
              }
              return true;
            }
            return false;
          }
        });
        return tray;}
      case "more":{
        TextView t=label("Loading more…",12,SOFT);t.setGravity(Gravity.CENTER);t.setPadding(0,dp(10),0,dp(10));
        return t;}
      case "stack":{
        LinearLayout l=box(false);render(f,l,n.getJSONArray(1));return l;}
      case "bubble":{
        boolean out=n.getBoolean(3);
        LinearLayout wrap=box(false);wrap.setGravity(out?Gravity.END:Gravity.START);
        LinearLayout b=box(false);b.setPadding(dp(12),dp(8),dp(12),dp(8));
        int bColor=out?BUBBLE_OUT:BUBBLE_IN;
        GradientDrawable bg=surface(bColor,22);
        if(n.optBoolean(7)){bg.setStroke(dp(3),AQUA);b.setAlpha(.85f);}
        b.setBackground(bg);
        JSONArray atts=n.optJSONArray(9);
        boolean media=atts!=null && atts.length()>0;
        // Size from the conversation viewport, independently of thumbnail loading.
        int viewport=list!=null && list.getWidth()>0 ? list.getWidth() : getResources().getDisplayMetrics().widthPixels;
        int max=(int)(viewport*0.84);
        JSONArray ents=n.optJSONArray(8);
        TextView body=label(name,16,contrastInk(bColor));body.setMaxWidth(max);
        if(ents!=null&&ents.length()>0){
          android.text.SpannableStringBuilder sb=new android.text.SpannableStringBuilder(name);
          for(int ei=0;ei<ents.length();ei++){
            JSONObject en=ents.optJSONObject(ei);if(en==null)continue;
            int st=en.optInt("start",-1),ed=en.optInt("end",-1);
            if(st<0||ed<=st||ed>name.length())continue;
            final String ek=en.optString("kind"),ev=en.optString("value");
            final long es=en.optLong("startMs",0),ee=en.optLong("endMs",0);
            sb.setSpan(new android.text.style.ClickableSpan(){
              public void onClick(View vw){
                if("address".equals(ek)){
                  new AlertDialog.Builder(Panel.this)
                    .setTitle(ev)
                    .setItems(new String[]{"Open in Maps","Add to Calendar","Copy address"},(dlg,which)->{
                      if(which==0)safe(()->event(f,a("entityTap","address",ev,es,ee,name)));
                      else if(which==1){
                        long nowMs=System.currentTimeMillis();
                        safe(()->event(f,a("entityTap","date",ev,nowMs,nowMs+3600000L,name)));
                      }else{
                        ((android.content.ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Address",ev));
                        toast("Address copied");
                      }
                    }).show();
                }else if("date".equals(ek)){
                  new AlertDialog.Builder(Panel.this)
                    .setTitle(ev)
                    .setItems(new String[]{"Add to Calendar","Copy"},(dlg,which)->{
                      if(which==0)safe(()->event(f,a("entityTap","date",ev,es,ee,name)));
                      else{
                        ((android.content.ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Date",ev));
                        toast("Copied");
                      }
                    }).show();
                }else{
                  safe(()->event(f,a("entityTap",ek,ev,es,ee,name)));
                }
              }
              public void updateDrawState(android.text.TextPaint ds){super.updateDrawState(ds);ds.setColor(AQUA);ds.setUnderlineText(true);}
            },st,ed,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
          }
          body.setText(sb);
          body.setMovementMethod(android.text.method.LinkMovementMethod.getInstance());
        }
        boolean hasVisual=false;
        if(media){
          for(int ai=0;ai<atts.length();ai++){
            JSONObject at=atts.optJSONObject(ai);if(at==null)continue;
            String ak=attachmentKind(at.optString("kind",""),at.optString("mime",""),at.optString("name",""),at.optString("path",""));
            if("image".equals(ak)||"video".equals(ak)){hasVisual=true;break;}
          }
        }
        boolean showBody=!name.trim().isEmpty()&&!(hasVisual&&"MMS attachment received".equals(name.trim()));
        if(showBody)b.addView(body);
        if(media){
          final JSONArray selectAct=n.getJSONArray(5);
          for(int ai=0;ai<atts.length();ai++){
            JSONObject at=atts.optJSONObject(ai);if(at==null)continue;
            final String aname=at.optString("name","file"),amime=at.optString("mime",""),apath=at.optString("path",""),atxt=at.optString("text","");
            String akind=attachmentKind(at.optString("kind",""),amime,aname,apath);
            final JSONArray tapAct=at.optJSONArray("tap")!=null?at.optJSONArray("tap"):("audio".equals(akind)?a("playAudio",apath):a("openAttachment",apath,amime));
            if("audio".equals(akind)){
              TextView play=label("Play voice note - "+aname,13,contrastInk(bColor));
              play.setPadding(0,dp(4),0,dp(2));
              play.setOnClickListener(vw->safe(()->event(f,tapAct)));
              b.addView(play);
              if(!atxt.isEmpty()){
                TextView tr=label("Transcript: "+atxt,13,secondaryInk(bColor));tr.setMaxWidth(max);b.addView(tr);
              }
            }else if("image".equals(akind)){
              boolean rendered=false;
              try{
                final boolean localRef=!(apath.startsWith("content://")||apath.startsWith("part"));
                java.io.File imgf=localRef?MediaFiles.file(this,apath):null;
                if(!localRef||(imgf!=null&&imgf.exists()&&imgf.length()>0)){
                  ImageView iv=new ImageView(this);iv.setAdjustViewBounds(true);
                  iv.setScaleType(ImageView.ScaleType.FIT_CENTER);iv.setContentDescription(aname);
                  iv.setTag(apath);
                  iv.setOnClickListener(vw->safe(()->event(f,tapAct)));
                  iv.setOnLongClickListener(vw->{safe(()->event(f,selectAct));return true;});
                  LinearLayout.LayoutParams ilp=new LinearLayout.LayoutParams(-1,dp(190));ilp.setMargins(0,dp(4),0,dp(4));
                  android.graphics.Bitmap cached=thumbCache.get(apath);
                  if(cached!=null){iv.setImageBitmap(cached);b.addView(iv,ilp);}
                  else{
                    b.addView(iv,ilp);
                    io.execute(()->{
                      try{
                        String resolved=localRef?apath:resolveAttachmentFileName(apath,amime);
                        java.io.File rf=MediaFiles.file(this,resolved);
                        if(!rf.exists()||rf.length()==0)return;
                        android.graphics.Bitmap bm=null;
                        try{
                          ImageDecoder.Source src=ImageDecoder.createSource(rf);
                          bm=ImageDecoder.decodeBitmap(src,(decoder,info,source)->{
                            int w=info.getSize().getWidth(),h=info.getSize().getHeight();
                            int maxEdge=Math.max(w,h);
                            if(maxEdge>1024){
                              float ratio=1024f/maxEdge;
                              decoder.setTargetSize(Math.max(1,Math.round(w*ratio)),Math.max(1,Math.round(h*ratio)));
                            }
                          });
                        }catch(Exception ignored){
                          android.graphics.BitmapFactory.Options o=new android.graphics.BitmapFactory.Options();o.inJustDecodeBounds=true;
                          android.graphics.BitmapFactory.decodeFile(rf.getAbsolutePath(),o);
                          o.inSampleSize=1;
                          while(Math.max(o.outWidth,o.outHeight)/o.inSampleSize>1024)o.inSampleSize*=2;
                          o.inJustDecodeBounds=false;
                          bm=android.graphics.BitmapFactory.decodeFile(rf.getAbsolutePath(),o);
                        }
                        if(bm!=null){
                          thumbCache.put(apath,bm);
                          final android.graphics.Bitmap finalBm=bm;
                          iv.post(()->{if(apath.equals(iv.getTag()))iv.setImageBitmap(finalBm);});
                        }
                      }catch(Exception ignored){}
                    });
                  }
                  rendered=true;
                }
              }catch(Exception ignored){}
              if(!rendered){
                TextView cap=label("Picture - "+aname,13,contrastInk(bColor));cap.setPadding(0,dp(4),0,dp(2));
                cap.setOnClickListener(vw->safe(()->event(f,tapAct)));
                b.addView(cap);
              }
            }else if("video".equals(akind)){
              FrameLayout tile=new FrameLayout(this);
              GradientDrawable tileBg=new GradientDrawable();
              tileBg.setCornerRadius(dp(14));
              tileBg.setColor(0xff0b1220);
              tile.setBackground(tileBg);
              tile.setClipToOutline(true);
              tile.setContentDescription("Play video "+aname);
              ImageView thumb=new ImageView(this);
              thumb.setScaleType(ImageView.ScaleType.CENTER_CROP);
              final String vkey="vid:"+apath;
              thumb.setTag(vkey);
              tile.addView(thumb,new FrameLayout.LayoutParams(-1,-1));
              TextView playBadge=label("\u25b6",24,Color.WHITE);
              playBadge.setGravity(Gravity.CENTER);
              playBadge.setPadding(dp(3),0,0,0);
              GradientDrawable circle=new GradientDrawable();
              circle.setShape(GradientDrawable.OVAL);
              circle.setColor(0xaa000000);
              circle.setStroke(dp(2),0xddffffff);
              playBadge.setBackground(circle);
              tile.addView(playBadge,new FrameLayout.LayoutParams(dp(56),dp(56),Gravity.CENTER));
              TextView durBadge=label("",12,Color.WHITE);
              durBadge.setPadding(dp(8),dp(3),dp(8),dp(3));
              GradientDrawable durBg=new GradientDrawable();
              durBg.setCornerRadius(dp(10));
              durBg.setColor(0xaa000000);
              durBadge.setBackground(durBg);
              String cachedDur=videoDurationCache.get(vkey);
              if(cachedDur!=null&&!cachedDur.isEmpty()){durBadge.setText(cachedDur);durBadge.setVisibility(View.VISIBLE);}
              else durBadge.setVisibility(View.GONE);
              FrameLayout.LayoutParams dlp=new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.END);
              dlp.setMargins(dp(8),dp(8),dp(8),dp(8));
              tile.addView(durBadge,dlp);
              android.graphics.Bitmap cachedFrame=thumbCache.get(vkey);
              if(cachedFrame!=null){thumb.setImageBitmap(cachedFrame);}
              else{
                final boolean localRef=!(apath.startsWith("content://")||apath.startsWith("part"));
                io.execute(()->{
                  android.media.MediaMetadataRetriever mmr=new android.media.MediaMetadataRetriever();
                  try{
                    String resolved=localRef?apath:resolveAttachmentFileName(apath,amime);
                    java.io.File vf=MediaFiles.file(this,resolved);
                    if(!vf.exists()||vf.length()==0)return;
                    mmr.setDataSource(vf.getAbsolutePath());
                    String durStr=mmr.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION);
                    String fmt=durStr!=null?formatDuration(Long.parseLong(durStr)):"";
                    if(!fmt.isEmpty())videoDurationCache.put(vkey,fmt);
                    android.graphics.Bitmap frame=mmr.getFrameAtTime(-1,android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC);
                    if(frame==null)frame=mmr.getFrameAtTime(0,android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC);
                    if(frame!=null)thumbCache.put(vkey,frame);
                    final android.graphics.Bitmap finalFrame=frame;
                    final String finalFmt=fmt;
                    thumb.post(()->{
                      if(!vkey.equals(thumb.getTag()))return;
                      if(finalFrame!=null)thumb.setImageBitmap(finalFrame);
                      if(!finalFmt.isEmpty()){durBadge.setText(finalFmt);durBadge.setVisibility(View.VISIBLE);}
                    });
                  }catch(Exception ignored){}
                  finally{try{mmr.release();}catch(Exception ignored){}}
                });
              }
              tile.setOnClickListener(vw->safe(()->event(f,tapAct)));
              tile.setOnLongClickListener(vw->{safe(()->event(f,selectAct));return true;});
              LinearLayout.LayoutParams vlp=new LinearLayout.LayoutParams(-1,dp(190));vlp.setMargins(0,dp(4),0,dp(4));
              b.addView(tile,vlp);
            }else{
              TextView doc=label("Open file - "+aname,13,contrastInk(bColor));doc.setPadding(0,dp(4),0,dp(2));
              doc.setOnClickListener(vw->safe(()->event(f,tapAct)));
              b.addView(doc);
              if(!atxt.isEmpty()){
                String ex=atxt.length()>140?atxt.substring(0,140)+"…":atxt;
                TextView tr=label(ex,12,secondaryInk(bColor));tr.setMaxWidth(max);b.addView(tr);
              }
            }
          }
          JSONArray fullSpec=n.optJSONArray(13);
          if(fullSpec!=null&&!hasVisual){
            TextView full=button(fullSpec.getString(0),false,()->event(f,fullSpec.getJSONArray(1)));
            b.addView(full);
          }
        }
        if(n.optBoolean(11)){
          long midRetry=n.optLong(12,0);
          if(midRetry>0){
            TextView retry=label("Not sent - Tap to retry",12,BG);
            retry.setBackground(surface(tint[4],12));retry.setPadding(dp(10),dp(4),dp(10),dp(4));
            retry.setOnClickListener(vw->safe(()->event(f,a("retryMessage",midRetry))));
            LinearLayout.LayoutParams rlp=new LinearLayout.LayoutParams(-2,-2);rlp.setMargins(0,dp(4),0,dp(2));
            b.addView(retry,rlp);
          }
        }
        String status=n.optString(6);
        TextView time=label(DateFormat.getDateTimeInstance(3,3).format(new Date(n.getLong(2)))+(status.isEmpty()?"":"   -   "+status),11,(n.getInt(4)==4&&!out)?tint[4]:secondaryInk(bColor));
        b.addView(time);
        b.setOnClickListener(v->safe(()->event(f,n.getJSONArray(5))));
        b.setOnLongClickListener(v->{safe(()->event(f,n.getJSONArray(5)));return true;});
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(media?max:-2,-2);lp.setMargins(0,dp(3),0,dp(3));
        lp.gravity=out?Gravity.END:Gravity.START;
        wrap.addView(b,lp);return wrap;}
      case "composer":{
        // One reply box per conversation that survives redraws, so typing, focus and the
        // keyboard are never lost when a new message arrives.
        String key=viewKey();
        if(composerField==null||!key.equals(composerKey)){
          // Switching threads: save the previous thread's typed draft now instead of dropping it.
          flushPendingDraft();
          String initDraft=n.optString(7,"");
          String draftThread=n.optString(8,"");
          int selStart=-1,selEnd=-1;
          if(restoredDraftThread!=null&&restoredDraftThread.equals(draftThread)){
            if(restoredDraftText!=null)initDraft=restoredDraftText;
            selStart=restoredDraftSelStart;selEnd=restoredDraftSelEnd;
            restoredDraftThread=null;restoredDraftText=null;
          }
          composerField=field(n.getString(2),initDraft);
          composerField.setBackground(null);
          composerField.setPadding(0,dp(9),0,dp(9));
          composerField.setMinHeight(dp(44));
          composerField.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
          composerField.setVerticalScrollBarEnabled(true);
          if(selStart>=0&&selEnd>=selStart&&selEnd<=initDraft.length())composerField.setSelection(selStart,selEnd);
          else composerField.setSelection(initDraft.length());
          composerField.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_MULTI_LINE|InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
          if(!draftThread.isEmpty()){
            composerField.addTextChangedListener(new TextWatcher(){
              public void beforeTextChanged(CharSequence s,int st,int c,int a){}
              public void onTextChanged(CharSequence s,int st,int b,int c){}
              public void afterTextChanged(Editable s){
                if(suppressDraftWatch)return;
                if(s.length()==0||s.length()==1)composerField.requestLayout();
                final String txt=s.toString();
                if(pendingDraft!=null)uiHandler.removeCallbacks(pendingDraft);
                final int gen=++draftGen;
                draftPendingText=txt;draftPendingThread=draftThread;
                pendingDraft=()->{
                  pendingDraft=null;draftPendingText=null;
                  io.execute(()->{
                    if(gen!=draftGen)return;
                    try{
                      db.execSQL("INSERT OR IGNORE INTO conversations(phone) VALUES(?)",new Object[]{draftThread});
                      db.execSQL("UPDATE conversations SET draft=? WHERE phone=?",new Object[]{txt,draftThread});
                    }catch(Exception ignored){}
                  });
                };
                uiHandler.postDelayed(pendingDraft,500);
              }
            });
          }
          composerKey=key;
          composerThread=draftThread;
        }
        if(composerField.getParent()!=null)((ViewGroup)composerField.getParent()).removeView(composerField);
        f.widgets.put(name,composerField);
        composerField.setHint(n.getString(2));
        composerField.setMaxLines(n.getInt(13));
        LinearLayout shell=box(false),bar=box(true);
        shell.setBackground(surface(CARD,24));shell.setPadding(dp(4),dp(3),dp(4),dp(3));
        int tap=dp(48);
        ImageButton plus=iconButton("plus","Attach a picture or file",()->event(f,n.getJSONArray(5)));
        bar.addView(plus,tap,tap);
        JSONArray ai=n.getJSONArray(9),take=n.optJSONArray(10);
        if(take==null)weight(bar,new Space(this));
        else{
          TextView stop=single(take.getString(1),13,INK,true);
          stop.setGravity(Gravity.CENTER);stop.setMinHeight(dp(44));
          stop.setBackground(surface(BG,22));
          stop.setOnClickListener(v->safe(()->event(f,take.getJSONArray(2))));
          weight(bar,stop);
        }
        TextView tools=button("AI",false,()->event(f,ai.getJSONArray(2)));
        tools.setPadding(0,0,0,0);tools.setTextColor(AQUA);
        tools.setContentDescription(ai.getString(1));tools.setTooltipText(ai.getString(1));
        tools.setBackgroundResource(android.R.drawable.list_selector_background);
        bar.addView(tools,tap,tap);
        bar.addView(iconButton("mic","Voice typing",()->event(f,n.getJSONArray(4))),tap,tap);
        ImageButton send=iconButton("send","Send",()->{cancelPendingDraft();event(f,n.getJSONArray(3));});
        send.setColorFilter(contrastInk(AQUA));
        send.setBackground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x44000000),
            new InsetDrawable(surface(AQUA,22),dp(3)),null));
        bar.addView(send,tap,tap);
        String file=n.optString(6,"");
        boolean attached=!file.isEmpty()&&!file.equals("null");
        if(attached){
          LinearLayout chip=box(true);
          TextView filename=single(file,14,INK,false);
          filename.setEllipsize(TextUtils.TruncateAt.MIDDLE);filename.setTooltipText(file);
          weight(chip,filename);
          chip.addView(iconButton("close","Remove attachment",()->event(f,n.getJSONArray(12))),tap,tap);
          chip.setBackground(surface(BG,20));shell.addView(chip);
        }
        String status=n.optString(11);
        if(!status.isEmpty()){
          TextView info=single(status,12,SOFT,false);
          info.setTooltipText(status);
          info.setOnClickListener(v->new AlertDialog.Builder(this).setTitle(ai.optString(1))
              .setMessage(status).setPositiveButton(android.R.string.ok,null).show());
          shell.addView(info);
        }
        shell.addView(new ComposeBar(composerField,bar,attached||take!=null));
        return shell;}
      case "empty":{
        LinearLayout l=box(false);l.setGravity(Gravity.CENTER);l.setPadding(0,dp(66),0,dp(66));
        ImageView icon=new ImageView(this);
        icon.setImageResource(getResources().getIdentifier("conversation","drawable",getPackageName()));
        icon.setColorFilter(AQUA);icon.setBackground(surface(CARD,30));icon.setPadding(dp(15),dp(15),dp(15),dp(15));
        l.addView(icon,new LinearLayout.LayoutParams(dp(60),dp(60)));l.addView(label(name,21,INK));
        l.addView(label(n.getString(2),14,SOFT));l.addView(node(f,n.getJSONArray(3)));return l;}
      case "meter":{
        int color=tint[n.getInt(2)];LinearLayout l=box(false);add(l,label(name,15,color));
        ProgressBar b=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        b.setMax(n.getInt(4));b.setProgress(n.getInt(3));
        b.setProgressTintList(android.content.res.ColorStateList.valueOf(color));
        l.addView(b,new LinearLayout.LayoutParams(-1,dp(8)));l.setPadding(0,dp(8),0,dp(10));return l;}
      default:throw new Exception("Unknown native control");
    }
  }
  static final android.util.LruCache<String,android.graphics.Bitmap> thumbCache=new android.util.LruCache<>(48);
  static final android.util.LruCache<String,String> videoDurationCache=new android.util.LruCache<>(48);
  final Handler uiHandler=new Handler(Looper.getMainLooper());
  final Runnable debouncedShow=()->{if(active&&!isDestroyed()){show();pollLive();}};
  BroadcastReceiver receiver =
      new BroadcastReceiver() {
        public void onReceive(Context c, Intent i) {
          uiHandler.removeCallbacks(debouncedShow);
          uiHandler.postDelayed(debouncedShow, 250);
        }
      };

  void persistActiveSession(){
    if(p==null)return;
    String activeThread=state.optString("thread","");
    if(activeThread.isEmpty()){
      p.edit().remove("activeNav").remove("activeScroll").remove("activeScrollKey").apply();
      return;
    }
    SharedPreferences.Editor ed=p.edit().putString("activeNav",state.toString());
    String key=viewKey();
    int[] pos=scrolls.get(key);
    if(pos!=null&&pos.length>=2){
      ed.putString("activeScrollKey",key)
        .putString("activeScroll",pos[0]+","+pos[1]+","+(pos.length>2?pos[2]:0));
    }else if(!key.equals(get("activeScrollKey"))){
      ed.remove("activeScrollKey").remove("activeScroll");
    }
    ed.apply();
  }
  void restorePersistedSession(boolean finishSupersededNotice){
    if(p==null)return;
    String savedNav=get("activeNav");
    if(savedNav.isEmpty())return;
    String savedKey=get("activeScrollKey");
    String savedScroll=get("activeScroll");
    safe(()->event(home,a("restoreSession",savedNav)));
    if(!state.optString("thread").isEmpty()){
      if(!savedKey.isEmpty()&&!savedScroll.isEmpty()){
        String[] parts=savedScroll.split(",");
        if(parts.length>=2){
          try{
            int[] pos=new int[]{
              Integer.parseInt(parts[0]),
              Integer.parseInt(parts[1]),
              parts.length>2?Integer.parseInt(parts[2]):0
            };
            scrolls.put(savedKey,pos);
            scrolls.put(viewKey(),pos);
          }catch(NumberFormatException ignored){}
        }
      }
      if(finishSupersededNotice&&!(this instanceof Notice)&&liveNotice!=null){
        Notice old=liveNotice.get();
        if(old!=null&&!old.isFinishing()&&!old.isDestroyed())old.finish();
        liveNotice=null;
      }
    }
  }
  boolean handleLaunchIntent(Intent in,boolean fresh){
    if(in==null)return false;
    long id=this instanceof Notice?in.getLongExtra("row",-1):-1;
    if(this instanceof Notice&&in.getBooleanExtra("digest",false)){
      if(fresh)safe(()->event(home,a("hubDigest")));
      return true;
    }
    if(this instanceof Notice&&in.hasExtra("draft")){
      if(fresh)safe(()->{
        String n=in.getStringExtra("draft");
        event(home,a("compose",n,((JSONArray)DispatchJob.change(this,a("agentRead",n))).getString(5)));
      });
      return true;
    }
    if(id>0){
      if(fresh)safe(()->event(home,a("openNotice",id)));
      return true;
    }
    if(Intent.ACTION_SENDTO.equals(in.getAction())&&in.getData()!=null){
      if(fresh){
        String addr=in.getData().getSchemeSpecificPart().split("\\?",-1)[0];
        safe(()->event(home,a("compose",addr,in.getStringExtra("sms_body"))));
      }
      return true;
    }
    if(fresh&&!on("intro2")){
      p.edit().putBoolean("intro",true).putBoolean("intro2",true).apply();
      safe(()->event(home,a("welcome")));
      return true;
    }
    return false;
  }
  public void onCreate(Bundle state) {
    super.onCreate(state);
    init(this);
    if(this instanceof Notice)liveNotice=new java.lang.ref.WeakReference<>((Notice)this);
    root = box(false);
    applyTheme();
    privacy(getWindow());
    insets(root);
    screen=new FrameLayout(this);
    screen.addView(root,new FrameLayout.LayoutParams(-1,-1));
    setContentView(screen);

    if(state!=null){
      safe(()->this.state=new JSONObject(state.getString("navigation","{}")));
      decodeScrolls(state.getString("scrolls",""),scrolls);
      restoredDraftThread=state.getString("draftThread",null);
      restoredDraftText=state.getString("draftText",null);
      restoredDraftSelStart=state.getInt("draftSelStart",-1);
      restoredDraftSelEnd=state.getInt("draftSelEnd",-1);
    }
    boolean handled=handleLaunchIntent(getIntent(),state==null);
    if(!handled&&state==null)restorePersistedSession(true);
  }
  @Override
  protected void onNewIntent(Intent intent){
    super.onNewIntent(intent);
    setIntent(intent);
    if(intent==null)return;
    if("local.filter.REVIEWS".equals(intent.getAction())){
      intent.setAction(null);
      safe(()->event(home,a("background")));
      return;
    }
    boolean hasTarget=(this instanceof Notice&&(intent.getBooleanExtra("digest",false)
        ||intent.hasExtra("draft")||intent.getLongExtra("row",-1)>0))
        ||(Intent.ACTION_SENDTO.equals(intent.getAction())&&intent.getData()!=null);
    if(hasTarget){
      flushPendingDraft();
      handleLaunchIntent(intent,true);
    }
  }
  public void onSaveInstanceState(Bundle b){
    remember();
    flushPendingDraft();
    persistActiveSession();
    super.onSaveInstanceState(b);
    b.putString("navigation",state.toString());
    b.putString("scrolls",encodeScrolls(scrolls));
    String activeThread=state.optString("thread","");
    if(composerField!=null&&!activeThread.isEmpty()&&activeThread.equals(composerThread)){
      b.putString("draftThread",activeThread);
      b.putString("draftText",composerField.getText().toString());
      b.putInt("draftSelStart",composerField.getSelectionStart());
      b.putInt("draftSelEnd",composerField.getSelectionEnd());
    }
  }
  public void onResume() {
    super.onResume();
    active = true;
    Smart.visible = true;
    MmsText.resume(this);
    syncSms();
    io.execute(()->{
      Context app=getApplicationContext();
      try{DispatchJob.change(app,a("resumePhone"));}catch(Exception e){error(app,e);}
      DispatchJob.schedule(app);
    });
    Smart.drain(this);
    IntentFilter f = new IntentFilter("local.filter.UPDATE");
    if (Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, f, Context.RECEIVER_NOT_EXPORTED);
    else registerReceiver(receiver, f);
    if(!(this instanceof Notice)&&state.optString("thread","").isEmpty()&&!get("activeNav").isEmpty()){
      restorePersistedSession(false);
    }
    show();
    if(videoWasPlaying&&activeVideoView!=null&&activeMediaDialog!=null&&activeMediaDialog.isShowing()){
      videoWasPlaying=false;
      try{activeVideoView.start();}catch(Exception ignored){}
    }
    if ("local.filter.REVIEWS".equals(getIntent().getAction())) {
      getIntent().setAction(null);
      safe(()->event(home,a("background")));
    }
  }

  static final java.util.concurrent.atomic.AtomicBoolean syncing=new java.util.concurrent.atomic.AtomicBoolean();
  static volatile long lastSyncMs=0;
  static volatile boolean lastSyncPrimary=false;
  void syncSms(){syncSms(false);}
  void syncSms(boolean force){
    boolean isPrim=Delivery.primary(this);
    if(!force && isPrim==lastSyncPrimary && (System.currentTimeMillis()-lastSyncMs)<30_000L)return;
    if(!granted("READ_SMS")||!syncing.compareAndSet(false,true))return;
    Context app=getApplicationContext();
    io.execute(()->{
      try{
        Delivery.recoverHeld(app);
        int count=history(app,true);
        backfill();
        blockSync(app);
        lastSyncMs=System.currentTimeMillis();
        lastSyncPrimary=isPrim;
        if(count>0)refresh(app);
      }catch(Exception e){error(app,e);}
      finally{syncing.set(false);}
    });
  }
  void cancelPendingDraft(){
    if(pendingDraft!=null)uiHandler.removeCallbacks(pendingDraft);
    pendingDraft=null;draftPendingText=null;draftPendingThread=null;draftGen++;
  }
  // Write a typed-but-not-yet-saved draft right away (leaving the app, switching threads or pressing Back).
  void flushPendingDraft(){
    if(pendingDraft!=null){
      uiHandler.removeCallbacks(pendingDraft);
      pendingDraft=null;
    }
    String txt=draftPendingText,thread=draftPendingThread;
    draftPendingText=null;draftPendingThread=null;
    if(composerField!=null&&composerThread!=null&&!composerThread.isEmpty()){
      txt=composerField.getText().toString();
      thread=composerThread;
    }
    if(txt==null||thread==null||thread.isEmpty()||db==null)return;
    draftGen++;
    try{
      db.execSQL("INSERT OR IGNORE INTO conversations(phone) VALUES(?)",new Object[]{thread});
      db.execSQL("UPDATE conversations SET draft=? WHERE phone=?",new Object[]{txt,thread});
    }catch(Exception ignored){}
  }
  public void onPause() {
    remember();
    flushPendingDraft();
    persistActiveSession();
    videoWasPlaying=false;
    if(activeVideoView!=null){
      try{if(activeVideoView.isPlaying()){videoWasPlaying=true;activeVideoView.pause();}}catch(Exception ignored){}
    }
    active = false;
    Smart.visible = false;
    ReviewJob.scheduleIfNeeded(this);
    uiHandler.removeCallbacks(debouncedShow);
    unregisterReceiver(receiver);
    super.onPause();
  }
  @Override
  protected void onStop(){
    remember();
    flushPendingDraft();
    persistActiveSession();
    super.onStop();
  }
  @Override
  protected void onDestroy(){
    dismissMediaDialog();
    if(audioPlayer!=null){
      try{audioPlayer.release();}catch(Exception ignored){}
      audioPlayer=null;
    }
    if(this instanceof Notice&&liveNotice!=null&&liveNotice.get()==this)liveNotice=null;
    super.onDestroy();
  }


  public void onBackPressed(){
    flushPendingDraft();
    if(!stack.isEmpty())dismiss(top());
    else safe(()->event(home,a("back")));
  }
  boolean granted(String permission) {
    return checkSelfPermission("android.permission." + permission) == 0;
  }

  boolean listening() {
    return getSystemService(NotificationManager.class)
        .isNotificationListenerAccessGranted(new ComponentName(this, Chats.class));
  }

  void document(int kind) {
    Intent pick =
        new Intent(kind == 4 ? Intent.ACTION_OPEN_DOCUMENT : Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(
                kind == 1
                    ? "text/csv"
                    : kind == 3
                        ? "application/json"
                        : kind == 4 ? "*/*" : "application/octet-stream");
    if (kind != 4)
      pick.putExtra(
          Intent.EXTRA_TITLE,
          "Spam-Denied__"
              + (kind == 1 ? "Messages" : kind == 2 ? "Backup" : "Configuration")
              + "__"
              + new java.text.SimpleDateFormat("yyyy-MM-dd__HH-mm-ssZ", Locale.US)
                  .format(new Date())
              + (kind == 1 ? ".csv" : kind == 2 ? ".mfb" : ".json"));
    startActivityForResult(pick, kind);
  }

  public void onActivityResult(int k, int result, Intent data) {
    super.onActivityResult(k, result, data);
    if(k==42){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->{
        try(android.database.Cursor contact=getContentResolver().query(data.getData(),
            new String[]{ContactsContract.CommonDataKinds.Phone.NUMBER},null,null,null)){
          if(contact!=null&&contact.moveToFirst())top().patch(top().widgets.containsKey("aiExcludeNumber")?"aiExcludeNumber":"to",contact.getString(0));
        }
      });return;
    }
    if(k==56){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null&&!avatarTarget.isEmpty()){
        final Uri picked=data.getData();
        final String key=avatarTarget;
        io.execute(()->{
          try(java.io.InputStream in=getContentResolver().openInputStream(picked)){
            if(in==null)return;
            Bitmap bm=BitmapFactory.decodeStream(in);
            if(bm==null)return;
            Bitmap scaled=Bitmap.createScaledBitmap(bm,192,192,true);
            try(java.io.FileOutputStream fos=new java.io.FileOutputStream(MediaFiles.file(this,avatarFileName(key)))){
              scaled.compress(Bitmap.CompressFormat.JPEG,85,fos);
            }
            avatarCache.remove(key);
            runOnUiThread(()->{toast("Contact photo updated");show();});
          }catch(Exception e){runOnUiThread(()->toast("Could not save photo: "+e.getMessage()));}
        });
      }
      return;
    }
    if(k==44){show();return;}
    if(k==52){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->{
        Uri uri=data.getData();
        String name=displayName(uri);
        String mime=getContentResolver().getType(uri);if(mime==null)mime="application/octet-stream";
        java.io.ByteArrayOutputStream buf=new java.io.ByteArrayOutputStream();
        try(java.io.InputStream in=getContentResolver().openInputStream(uri)){
          byte[] chunk=new byte[8192];int n;
          while((n=in.read(chunk))>0){buf.write(chunk,0,n);if(buf.size()>5_000_000)throw new Exception("That file is larger than 5 MB");}
        }
        String b64=android.util.Base64.encodeToString(buf.toByteArray(),android.util.Base64.NO_WRAP);
        event(top(),a(textAction,name,b64,mime,true));
      });
      return;
    }
    if(k==53){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->{
        try(android.database.Cursor ct=getContentResolver().query(data.getData(),
            new String[]{ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME,ContactsContract.CommonDataKinds.Phone.NUMBER},null,null,null)){
          if(ct!=null&&ct.moveToFirst()&&composerField!=null){
            String entry=ct.getString(0)+": "+ct.getString(1);
            String cur=composerField.getText().toString();
            composerField.setText(cur.isEmpty()?entry:cur+"\n"+entry);
            composerField.setSelection(composerField.length());
          }
        }
      });
      return;
    }
    if(k==48){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->{
        Uri uri=data.getData();
        java.io.ByteArrayOutputStream buf=new java.io.ByteArrayOutputStream();
        try(java.io.InputStream in=getContentResolver().openInputStream(uri)){
          byte[] chunk=new byte[8192];int n;
          while((n=in.read(chunk))>0){buf.write(chunk,0,n);if(buf.size()>2_000_000)throw new Exception("That file is larger than 2 MB");}
        }
        event(top(),a(textAction,displayName(uri),buf.toString("UTF-8")));
      });
      return;
    }
    if(k==49){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->{
        try(java.io.OutputStream out=getContentResolver().openOutputStream(data.getData(),"wt")){out.write(textOut.getBytes("UTF-8"));}
        textOut="";toast("File saved");
      });
      return;
    }
    if(k==55){
      if(result==RESULT_OK&&!cameraFile.isEmpty())safe(()->{
        java.io.File cf=MediaFiles.file(this,cameraFile);
        if(cf.exists()&&cf.length()>0){
          p.edit().putString("attachFile",cameraFile).putString("attachType","image/jpeg").putString("attachName","photo.jpg").apply();
          toast("Photo attached");
          show();
        }
      });
      return;
    }
    if(k==47){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->attached(data.getData()));
      return;
    }
    if(k==46){
      ArrayList<String> said=data==null?null:data.getStringArrayListExtra(android.speech.RecognizerIntent.EXTRA_RESULTS);
      if(result==RESULT_OK&&said!=null&&!said.isEmpty()&&composerField!=null){
        String now=composerField.getText().toString();
        composerField.setText(now.isEmpty()?said.get(0):now+" "+said.get(0));
        composerField.setSelection(composerField.length());
      }
      return;
    }
    if (k == 21) {
      syncSms(true);
      toast(Delivery.primary(this)?"Direct SMS and screening enabled":"Companion mode · choose Spam Denied for direct SMS");
      show();
      return;
    }
    String password = pw;
    pw = "";
    if (result != RESULT_OK || data == null) return;
    Uri uri = data.getData();
    background(
        () -> {
          if ((k == 2 || k == 4) && password.isEmpty())
            throw new Exception("Re-enter the backup password");
          if (k == 4) return Files.restore(this, uri, password) + " messages restored";
          Files.write(this, uri, k, password);
          return "Export saved";
        });
  }

  public void onRequestPermissionsResult(int code,String[] names,int[] results){
    super.onRequestPermissionsResult(code,names,results);
    if(code==46)syncSms(true);
    if(code==43){safe(()->event(top(),a("check50",true)));return;}
    if(code==47){
      boolean granted=results.length>0;
      for(int r:results)if(r!=0)granted=false;
      if(granted){toast("Calendar permission granted");show();}
      else safe(()->event(top(),a("permissionDenied")));
      return;
    }
    if(results.length>0&&results[0]==0){
      if(code==13)safe(()->event(top(),a("import")));
      else show();
    }else safe(()->event(top(),a("permissionDenied")));
  }
}
