import java.io.*;
import java.lang.reflect.*;
import java.nio.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicLong;

/** Reflection transport. Gameplay formulas are executed from projected class Code. */
public class Oracle {
  static Class<?> cls(String name) throws Exception { return Class.forName(name); }
  static Field field(Class<?> c,String n) throws Exception { for(Class<?> p=c;p!=null;p=p.getSuperclass())try{Field f=p.getDeclaredField(n);f.setAccessible(true);return f;}catch(NoSuchFieldException missing){}throw new NoSuchFieldException(n); }
  static void put(Object o,String n,Object v) throws Exception { field(o.getClass(),n).set(o,v); }
  static Object get(Object o,String n) throws Exception {return field(o.getClass(),n).get(o);}
  static Object make(String name) throws Exception { Constructor<?> c=cls(name).getDeclaredConstructor();c.setAccessible(true);return c.newInstance(); }
  static Object call(Object o,String name,Class<?>[] types,Object... args) throws Exception {
    Class<?> c=o instanceof Class<?>?(Class<?>)o:o.getClass();
    Method m=null;for(Class<?> p=c;p!=null;p=p.getSuperclass())try{m=p.getDeclaredMethod(name,types);break;}catch(NoSuchMethodException missing){}if(m==null)throw new NoSuchMethodException(name);m.setAccessible(true);
    return m.invoke(o instanceof Class<?>?null:o,args);
  }
  static Object invoke(Object o,String name,Object... args) throws Exception {
    Class<?>[] ts=Arrays.stream(args).map(x->x instanceof Float?float.class:x instanceof Integer?int.class:x instanceof Boolean?boolean.class:x.getClass()).toArray(Class<?>[]::new);
    return call(o,name,ts,args);
  }
  static Map<String,Object> obj(Object... kv){Map<String,Object> m=new LinkedHashMap<>();for(int i=0;i<kv.length;i+=2)m.put((String)kv[i],kv[i+1]);return m;}
  @SuppressWarnings("unchecked") static Map<String,Object> map(Object x){return (Map<String,Object>)x;}
  @SuppressWarnings("unchecked") static List<Object> list(Object x){return (List<Object>)x;}
  static int i(Map<String,Object> m,String k,int d){return m.containsKey(k)?((Number)m.get(k)).intValue():d;}
  static boolean b(Map<String,Object> m,String k){return Boolean.TRUE.equals(m.get(k));}
  static String s(Map<String,Object> m,String k,String d){return m.containsKey(k)?String.valueOf(m.get(k)):d;}
  static float f(String bits){return Float.intBitsToFloat((int)Long.parseUnsignedLong(bits,16));}
  static double d(String bits){return Double.longBitsToDouble(Long.parseUnsignedLong(bits,16));}
  static String hf(float x){return String.format("%08x",Float.floatToRawIntBits(x));}
  static String hd(double x){return String.format("%016x",Double.doubleToRawLongBits(x));}
  static String hi(int x){return String.format("%08x",x);}
  static String hl(long x){return String.format("%016x",x);}
  static Throwable cause(Throwable x){while(x instanceof InvocationTargetException)x=((InvocationTargetException)x).getCause();return x;}
  static String hex(byte[] bytes){return HexFormat.of().formatHex(bytes);}
  static String unitsString(Object units){if(units==null)return null;List<Object> a=list(units);char[] chars=new char[a.size()];for(int j=0;j<a.size();j++)chars[j]=(char)((Number)a.get(j)).intValue();return new String(chars);}
  static List<Integer> units(String x){List<Integer> a=new ArrayList<>();for(int j=0;j<x.length();j++)a.add((int)x.charAt(j));return a;}

  static Object numeric(Map<String,Object> x) {
    String op=s(x,"op","");String a=s(x,"a","0"),b=s(x,"b","0");
    try {
      String out=switch(op){
        case "iadd"->hi(Integer.parseInt(a)+Integer.parseInt(b)); case "isub"->hi(Integer.parseInt(a)-Integer.parseInt(b));
        case "imul"->hi(Integer.parseInt(a)*Integer.parseInt(b)); case "idiv"->hi(Integer.parseInt(a)/Integer.parseInt(b));
        case "irem"->hi(Integer.parseInt(a)%Integer.parseInt(b)); case "ishl"->hi(Integer.parseInt(a)<<Integer.parseInt(b));
        case "ishr"->hi(Integer.parseInt(a)>>Integer.parseInt(b)); case "iushr"->hi(Integer.parseInt(a)>>>Integer.parseInt(b));
        case "ladd"->hl(Long.parseLong(a)+Long.parseLong(b));case "lsub"->hl(Long.parseLong(a)-Long.parseLong(b));
        case "lmul"->hl(Long.parseLong(a)*Long.parseLong(b));case "ldiv"->hl(Long.parseLong(a)/Long.parseLong(b));
        case "lrem"->hl(Long.parseLong(a)%Long.parseLong(b));case "lshl"->hl(Long.parseLong(a)<<Integer.parseInt(b));
        case "lshr"->hl(Long.parseLong(a)>>Integer.parseInt(b));case "lushr"->hl(Long.parseLong(a)>>>Integer.parseInt(b));
        case "fmin"->hf(Math.min(f(a),f(b)));case "fmax"->hf(Math.max(f(a),f(b)));
        case "dmin"->hd(Math.min(d(a),d(b)));case "dmax"->hd(Math.max(d(a),d(b)));
        case "f2i"->hi((int)f(a));case "f2l"->hl((long)f(a));case "d2i"->hi((int)d(a));case "d2l"->hl((long)d(a));
        case "string_hash"->hi(unitsString(x.get("units")).hashCode());
        default->throw new IllegalArgumentException("Unsupported numeric op "+op);
      };return obj("bits",out);
    }catch(ArithmeticException e){return obj("exception",e.getClass().getSimpleName());}
  }

  static Object random(Map<String,Object> x) throws Exception {
    Random r=new Random(Long.parseLong(s(x,"seed","0")));
    Object pz=make("zombie.core.random.RandAbstract");put(pz,"rand",r);
    if(x.containsKey("pz_id"))put(pz,"id",i(x,"pz_id",0));
    List<Object> results=new ArrayList<>();
    for(Object raw:list(x.get("ops"))){Map<String,Object> z=map(raw);String op=s(z,"op","");Object value;
      try{value=switch(op){
        case "nextInt"->Integer.toString(z.containsKey("bound")?r.nextInt(Integer.parseInt(s(z,"bound","0"))):r.nextInt());
        case "nextLong"->Long.toString(r.nextLong());case "nextFloat"->hf(r.nextFloat());case "nextDouble"->hd(r.nextDouble());
        case "nextBoolean"->r.nextBoolean();case "nextBytes"->{byte[] bytes=new byte[i(z,"count",0)];r.nextBytes(bytes);yield hex(bytes);}
        case "pzNextInt"->String.valueOf(call(pz,"Next",new Class<?>[]{int.class},Integer.parseInt(s(z,"bound","0"))));
        case "pzNextLong"->String.valueOf(call(pz,"Next",new Class<?>[]{long.class},Long.parseLong(s(z,"bound","0"))));
        case "pzRangeInt"->String.valueOf(call(pz,"Next",new Class<?>[]{int.class,int.class},Integer.parseInt(s(z,"min","0")),Integer.parseInt(s(z,"max","0"))));
        case "pzRangeLong"->String.valueOf(call(pz,"Next",new Class<?>[]{long.class,long.class},Long.parseLong(s(z,"min","0")),Long.parseLong(s(z,"max","0"))));
        case "pzRangeFloat"->hf((Float)call(pz,"Next",new Class<?>[]{float.class,float.class},f(s(z,"min","00000000")),f(s(z,"max","00000000"))));
        default->throw new IllegalArgumentException("Unsupported RNG op "+op);
      };results.add(obj("op",op,"value",value));}
      catch(Throwable e){Throwable c=cause(e);if(!(c instanceof IllegalArgumentException))throw e;results.add(obj("op",op,"exception",c.getClass().getSimpleName()));}
    }
    Field seed=Random.class.getDeclaredField("seed");seed.setAccessible(true);
    return obj("results",results,"state",Long.toString(((AtomicLong)seed.get(r)).get()),"pzId",get(pz,"id"));
  }

  static Object stringCodec(String family,Map<String,Object> x) throws Exception {
    boolean stream=family.equals("string_stream"); byte[] bytes;
    Class<?> gw=cls("zombie.GameWindow");Object utf=make("zombie.GameWindow$StringUTF");
    if(x.containsKey("hex"))bytes=HexFormat.of().parseHex(s(x,"hex",""));
    else{
      String value=unitsString(x.get("units"));
      if(stream){ByteArrayOutputStream out=new ByteArrayOutputStream();call(gw,"WriteString",new Class<?>[]{DataOutputStream.class,String.class},new DataOutputStream(out),value);bytes=out.toByteArray();}
      else{ByteBuffer buffer=ByteBuffer.allocate(300000);call(utf,"save",new Class<?>[]{ByteBuffer.class,String.class},buffer,value);bytes=Arrays.copyOf(buffer.array(),buffer.position());}
    }
    try{
      String decoded;int consumed;
      if(stream){ByteArrayInputStream in=new ByteArrayInputStream(bytes);decoded=(String)call(gw,"ReadString",new Class<?>[]{DataInputStream.class},new DataInputStream(in));consumed=bytes.length-in.available();}
      else{ByteBuffer buffer=ByteBuffer.wrap(bytes);decoded=(String)call(utf,"load",new Class<?>[]{ByteBuffer.class},buffer);consumed=buffer.position();}
      if(x.containsKey("hex"))return obj("decoded_units",units(decoded),"consumed",consumed);
      return obj("hex",hex(bytes),"decoded_units",units(decoded));
    }catch(Throwable e){Throwable c=cause(e);if(x.containsKey("hex"))return obj("exception",c.getClass().getSimpleName());return obj("hex",hex(bytes),"exception",c.getClass().getSimpleName());}
  }

  static Object capacity(Map<String,Object>x,boolean effective)throws Exception{
    Object c=container("c",i(x,"capacity",0),s(x,"parent",b(x,"character")?"character":b(x,"corpse")?"corpse":"object"));
    put(c,"oracleOccupied",b(x,"occupied"));if(b(x,"vehicle"))put(c,"vehiclePart",make("zombie.vehicles.VehiclePart"));
    if(b(x,"containing"))put(c,"containingItem",new zombie.inventory.InventoryItem(99,"bag"));
    put(c,"type",b(x,"floor")?"floor":"container");
    if(!effective)return obj("value",invoke(c,"getCapacity"));
    zombie.characters.IsoGameCharacter actor=new zombie.characters.IsoGameCharacter();actor.organized=b(x,"organized");actor.disorganized=b(x,"disorganized");
    return obj("value",call(c,"getEffectiveCapacity",new Class<?>[]{zombie.characters.IsoGameCharacter.class},x.containsKey("actor_present")&&!b(x,"actor_present")?null:actor));
  }
  static Object container(String name,int id,String parent)throws Exception{
    Object c=make("zombie.inventory.ItemContainer");put(c,"id",id);put(c,"capacity",id);put(c,"items",new ArrayList<>());put(c,"oracleName",name);put(c,"type","container");
    Object p=switch(parent){case "none"->null;case "character"->new zombie.characters.IsoGameCharacter();case "corpse"->new zombie.iso.objects.IsoDeadBody();case "trough"->new zombie.iso.objects.IsoFeedingTrough();case "mannequin"->new zombie.iso.objects.IsoMannequin();default->new zombie.iso.IsoObject();};
    if(p!=null)((zombie.iso.IsoObject)p).oracleName=name;put(c,"parent",p);return c;
  }
  static Object baseAction(Map<String,Object>x)throws Exception{
    Class<?> type=cls("zombie.characters.CharacterTimedActions.BaseAction");Object a=type.getConstructor(zombie.characters.IsoGameCharacter.class).newInstance(new zombie.characters.IsoGameCharacter());
    Map<String,Object> initial=map(x.get("initial"));
    String[][] floats={{"current","currentTime"},{"last","lastTime"},{"prev","prevLastTime"},{"delta","delta"}};
    for(String[] pair:floats)if(initial.containsKey(pair[0]))put(a,pair[1],f(s(initial,pair[0],"00000000")));
    put(a,"maxTime",i(initial,"max",60));
    String[][] bools={{"wait","waitForFinished"},{"started","started"},{"force_stop","forceStop"},{"force_complete","forceComplete"}};
    for(String[] pair:bools)put(a,pair[1],b(initial,pair[0]));
    List<Object> states=new ArrayList<>();
    for(Object raw:list(x.get("steps"))){Map<String,Object> step=map(raw);String op=s(step,"op","");
      switch(op){case "update"->{zombie.GameTime.multiplier=f(s(step,"multiplier","3f800000"));invoke(a,"update");}
        case "reset"->invoke(a,"reset");case "set_delta"->invoke(a,"setJobDelta",f(s(step,"value","00000000")));
        case "reset_delta"->invoke(a,"resetJobDelta");case "start"->invoke(a,"start");
        case "wait"->put(a,"waitForFinished",b(step,"wait"));case "force_stop"->invoke(a,"forceStop");case "force_complete"->invoke(a,"forceComplete");
        default->throw new IllegalArgumentException("bad action op "+op);}
      Map<String,Object> state=obj();for(String[] pair:floats)state.put(pair[0],hf((Float)get(a,pair[1])));
      state.put("max",get(a,"maxTime"));for(String[] pair:bools)state.put(pair[0],get(a,pair[1]));
      state.put("finished",invoke(a,"finished"));state.put("stalled",invoke(a,"hasStalled"));states.add(state);
    }return obj("states",states);
  }
  static Object thermal(Map<String,Object>x,boolean body)throws Exception{
    Object t=make("zombie.characters.BodyDamage.Thermoregulator");
    if(body){put(t,"primTotal",f(s(x,"primary","00000000")));put(t,"secTotal",f(s(x,"secondary","00000000")));invoke(t,"updateBodyMultipliers");return obj("fluids",hd((Double)get(t,"fluidsMultiplier")),"energy",hd((Double)get(t,"energyMultiplier")),"fatigue",hd((Double)get(t,"fatigueMultiplier")));}
    List<Object> nodes=list(x.get("nodes"));Object array=Array.newInstance(cls("zombie.characters.BodyDamage.Thermoregulator$ThermalNode"),nodes.size());
    for(int j=0;j<nodes.size();j++){Map<String,Object> n=map(nodes.get(j));Object node=make("zombie.characters.BodyDamage.Thermoregulator$ThermalNode");put(node,"skinCelcius",f(s(n,"skin","42040000")));put(node,"skinSurface",f(s(n,"surface","3f800000")));String part=s(n,"part","other");String pn=switch(part){case "hand"->"Hand_L";case "forearm"->"ForeArm_R";case "upperarm"->"UpperArm_L";default->"Head";};put(node,"bodyPartType",Enum.valueOf((Class)cls("zombie.characters.BodyDamage.BodyPartType"),pn));Array.set(array,j,node);}
    put(t,"nodes",array);return obj("value",hf((Float)invoke(t,"getTimedActionTimeModifier")));
  }
  static Object netAction(Map<String,Object>x)throws Exception{
    zombie.network.GameServer.server=true;zombie.network.GameClient.client=false;
    Object a=make("zombie.core.Action");field(a.getClass(),"lastId").set(null,(byte)i(x,"last_id",0));
    zombie.GameTime.serverMillis=Long.parseLong(s(x,"start_ms","0"));zombie.network.server.AnimEventEmulator.max=Long.parseLong(s(x,"fallback_ms","1000"));put(a,"oracleDuration",f(s(x,"duration","00000000")));
    call(a,"set",new Class<?>[]{zombie.characters.IsoPlayer.class},new zombie.characters.IsoPlayer());
    Class<?> manager=cls("zombie.core.ActionManager");java.util.Queue<Object> queue=(java.util.Queue<Object>)field(manager,"actions").get(null);queue.clear();queue.add(a);
    List<Object> states=new ArrayList<>();for(Object raw:list(x.get("steps"))){Map<String,Object> step=map(raw);put(a,"oraclePerformed",false);String op=s(step,"op","");
      switch(op){case "accept"->put(a,"state",zombie.core.Transaction.TransactionState.Accept);case "reject"->put(a,"state",zombie.core.Transaction.TransactionState.Reject);
        case "update"->{zombie.GameTime.serverMillis=Long.parseLong(s(step,"now_ms","0"));put(a,"oraclePerformResult",b(step,"perform"));call(manager,"update",new Class<?>[]{});}
        case "set_time"->{zombie.GameTime.serverMillis=Long.parseLong(s(step,"start_ms","0"));zombie.network.server.AnimEventEmulator.max=Long.parseLong(s(step,"fallback_ms","1000"));put(a,"oracleDuration",f(s(step,"duration","00000000")));invoke(a,"setTimeData");}
        default->throw new IllegalArgumentException("bad net op "+op);}
      states.add(obj("id",get(a,"id"),"last_id",field(a.getClass(),"lastId").get(null),"state",get(a,"state").toString(),"start_ms",get(a,"startTime").toString(),"duration",get(a,"duration").toString(),"end_ms",get(a,"endTime").toString(),"performed",get(a,"oraclePerformed")));
    }return obj("states",states);
  }
  static Object gameTime(Map<String,Object>x)throws Exception{
    Object t=make("oracle.ReferenceTime");String[][] props={{"multiplier","multiplier"},{"fps_multiplier","fpsMultiplier"},{"bias","multiplierBias"},{"per_object","perObjectMultiplier"},{"minutes_per_day","minutesPerDay"},{"time_of_day","timeOfDay"}};
    for(String[] pair:props)put(t,pair[1],f(s(x,pair[0],pair[0].equals("minutes_per_day")?"41f00000":pair[0].equals("time_of_day")?"40e00000":"3f800000")));
    put(t,"nightsSurvived",i(x,"nights",0));zombie.network.GameServer.server=b(x,"server");zombie.network.GameClient.client=b(x,"client");zombie.network.GameServer.fastForward=b(x,"server_fast");zombie.network.GameClient.fastForward=b(x,"client_fast");
    zombie.characters.IsoPlayer.present=b(x,"player_present");zombie.characters.IsoPlayer.asleep=b(x,"all_asleep");zombie.core.PerformanceSettings.fps=i(x,"lock_fps",60);
    zombie.network.ServerOptions.instance.fastForwardMultiplier.value=d(s(x,"fast_forward","4034000000000000"));zombie.SlowMotionMultiplier.value=f(s(x,"slow_motion","3f800000"));
    field(cls("zombie.GameWindow"),"oracleIngame").set(null,b(x,"ingame"));zombie.debug.DebugOptions.instance.freezeTimeOfDay.value=b(x,"freeze");
    float value=(Float)invoke(t,"getMultiplier");Object out=obj("value",hf(value),"time_delta",hf((Float)invoke(t,"getTimeDeltaFromMultiplier",value)),"real_seconds",hf((Float)invoke(t,"getRealworldSecondsSinceLastUpdate")),"world_age",hd((Double)invoke(t,"getWorldAgeHours")),"delta_minutes",hf((Float)invoke(t,"getDeltaMinutesPerDay")),"hour_increment",hf((Float)invoke(t,"oracleAdvanceTime")),"new_time_of_day",hf((Float)get(t,"timeOfDay")));
    return out;
  }
  static Object stats(Map<String,Object>x)throws Exception{
    Object def=make("zombie.characters.CharacterStat"),stats=make("zombie.characters.Stats");Class<?> statType=cls("zombie.characters.CharacterStat");
    if(x.containsKey("stat"))def=field(statType,s(x,"stat","THIRST")).get(null);else{put(def,"minimumValue",f(s(x,"min","00000000")));put(def,"maximumValue",f(s(x,"max","3f800000")));put(def,"defaultValue",f(s(x,"default","00000000")));}
    if(x.get("initial")!=null)((Map<Object,Object>)get(stats,"stats")).put(def,f(s(x,"initial","00000000")));
    List<Object> states=new ArrayList<>();for(Object raw:list(x.get("steps"))){Map<String,Object> step=map(raw);String op=s(step,"op","");Object changed;
      if(op.equals("reset"))changed=call(stats,"reset",new Class<?>[]{statType},def);else changed=call(stats,op,new Class<?>[]{statType,float.class},def,f(s(step,"value","00000000")));
      states.add(obj("value",hf((Float)call(stats,"get",new Class<?>[]{statType},def)),"changed",changed,"at_min",call(stats,"isAtMinimum",new Class<?>[]{statType},def),"at_max",call(stats,"isAtMaximum",new Class<?>[]{statType},def),"above_min",call(stats,"isAboveMinimum",new Class<?>[]{statType},def)));
    }return obj("states",states);
  }
  static Object statDefinitions()throws Exception{
    Object[] defs=(Object[])field(cls("zombie.characters.CharacterStat"),"ORDERED_STATS").get(null);List<Object> out=new ArrayList<>();
    for(Object def:defs)out.add(obj("name",invoke(def,"getId"),"min",hf((Float)invoke(def,"getMinimumValue")),"max",hf((Float)invoke(def,"getMaximumValue")),"default",hf((Float)invoke(def,"getDefaultValue"))));return obj("definitions",out);
  }
  @SuppressWarnings("unchecked") static Object itemUse(Map<String,Object>x)throws Exception{
    Object c=container("container",100000,s(x,"parent","object"));
    zombie.inventory.InventoryItem original=b(x,"hand_weapon")?new zombie.inventory.types.HandWeapon():new zombie.inventory.InventoryItem(7,"original");original.id=7;original.key="original";Object script=make("zombie.scripting.objects.Item");put(script,"disappear",b(x,"disappear"));
    put(original,"scriptItem",script);put(original,"uses",i(x,"uses",1));put(original,"module",s(x,"module","Base"));put(original,"replaceOnUse",x.get("replace_on_use"));put(original,"favorite",b(x,"favorite"));put(original,"modelIndex",i(x,"model_index",0));
    List<Object> colors=x.containsKey("colors")?list(x.get("colors")):Arrays.asList("3f800000","3f800000","3f800000");String[] names={"colorRed","colorGreen","colorBlue"};for(int j=0;j<3;j++)put(original,names[j],f(colors.get(j).toString()));
    if(b(x,"owned")){original.container=(zombie.inventory.ItemContainer)c;((List<Object>)get(c,"items")).add(original);}
    oracle.Hooks.factorySuccess=b(x,"factory_success");oracle.Hooks.replacementIndex=0;oracle.Hooks.replacements.clear();oracle.Hooks.replacementTypes.clear();zombie.network.GameServer.server=b(x,"server");
    List<Object> states=new ArrayList<>();for(Object raw:list(x.get("steps"))){Map<String,Object> step=map(raw);oracle.Events.values.clear();call(original,"Use",new Class<?>[]{boolean.class,boolean.class,boolean.class},b(step,"force"),b(step,"ignore_replace"),b(step,"sync"));
      List<String> keys=new ArrayList<>();for(Object it:(List<Object>)get(c,"items"))keys.add(((zombie.inventory.InventoryItem)it).key);List<Object> replacements=new ArrayList<>();
      for(int j=0;j<oracle.Hooks.replacements.size();j++){Object r=oracle.Hooks.replacements.get(j);List<String> rgb=new ArrayList<>();for(String name:names)rgb.add(hf((Float)get(r,name)));replacements.add(obj("key",get(r,"key"),"type",oracle.Hooks.replacementTypes.get(j),"colors",rgb,"custom_color",get(r,"customColor"),"model_index",get(r,"modelIndex"),"favorite",get(r,"favorite")));}
      states.add(obj("uses",get(original,"uses"),"owned",original.container!=null,"container_items",keys,"replacements",replacements,"events",new ArrayList<>(oracle.Events.values)));
    }return obj("states",states);
  }
  static Object luaAction(Map<String,Object>x)throws Exception{
    oracle.LuaTable table=new oracle.LuaTable();table.meta=new oracle.LuaTable();
    if(!b(x,"custom_sync"))table.meta.rawset("complete","complete");
    Map<String,Object> initial=map(x.get("initial"));table.rawset("maxTime",(double)i(initial,"max",60));table.rawset("loopedAction",true);
    for(String name:new String[]{"start","update","stop","perform","complete","isValid"})table.rawset(name,name);
    table.validValue=switch(s(x,"valid_return","true")){case "true"->Boolean.TRUE;case "false"->Boolean.FALSE;case "number"->1.0;default->null;};
    Class<?> type=cls("zombie.characters.CharacterTimedActions.LuaTimedActionNew");Constructor<?> ctor=type.getConstructor(se.krka.kahlua.vm.KahluaTable.class,zombie.characters.IsoGameCharacter.class);
    Object a=ctor.newInstance(table,new zombie.characters.IsoPlayer());table.owner=a;
    String[][] floats={{"current","currentTime"},{"last","lastTime"},{"prev","prevLastTime"},{"delta","delta"}};
    for(String[] pair:floats)if(initial.containsKey(pair[0]))put(a,pair[1],f(s(initial,pair[0],"00000000")));
    String[][] bools={{"wait","waitForFinished"},{"started","started"},{"force_stop","forceStop"},{"force_complete","forceComplete"}};
    for(String[] pair:bools)if(initial.containsKey(pair[0]))put(a,pair[1],b(initial,pair[0]));
    zombie.network.GameClient.client=b(x,"client");List<Object> states=new ArrayList<>();
    for(Object raw:list(x.get("steps"))){Map<String,Object> step=map(raw);String op=s(step,"op","");oracle.Events.values.clear();Object valid=null;
      zombie.GameTime.multiplier=f(s(step,"multiplier","3f800000"));oracle.LuaHooks.done=b(step,"done");oracle.LuaHooks.rejected=b(step,"rejected");oracle.LuaHooks.looped=b(step,"looped");oracle.LuaHooks.duration=i(step,"net_duration",0);
      if(op.equals("valid"))valid=invoke(a,"valid");else invoke(a,op);
      Map<String,Object> state=obj();for(String[] pair:floats)state.put(pair[0],hf((Float)get(a,pair[1])));state.put("max",get(a,"maxTime"));for(String[] pair:bools)state.put(pair[0],get(a,pair[1]));
      state.put("transaction_id",get(a,"transactionId"));state.put("valid",valid);Object mt=table.rawget("maxTime");state.put("table_max",mt==null?null:hd((Double)mt));state.put("events",new ArrayList<>(oracle.Events.values));states.add(state);
    }return obj("states",states);
  }
  static Object netDuration(Map<String,Object>x)throws Exception{
    Object n=make("zombie.core.NetTimedAction");oracle.LuaTable table=new oracle.LuaTable();for(String name:new String[]{"getDuration","adjustMaxTime","complete"})table.rawset(name,name);
    table.duration=d(s(x,"duration","0000000000000000"));table.adjusted=d(s(x,"adjusted","0000000000000000"));table.durationSuccess=b(x,"success");table.adjustSuccess=b(x,"adjust_success");table.completeValue=switch(s(x,"complete_result","true")){case "true"->true;case "false"->false;default->null;};
    put(n,"action",b(x,"action_present")?table:null);zombie.network.GameServer.server=b(x,"server");oracle.Events.values.clear();float duration=(Float)invoke(n,"getDuration");boolean performed=(Boolean)invoke(n,"perform");return obj("duration",hf(duration),"performed",performed,"events",new ArrayList<>(oracle.Events.values));
  }
  @SuppressWarnings("unchecked") static Object inventory(Map<String,Object>x)throws Exception{
    LinkedHashMap<String,Object> cs=new LinkedHashMap<>();LinkedHashMap<String,zombie.inventory.InventoryItem> items=new LinkedHashMap<>();
    for(Object raw:list(x.get("containers"))){Map<String,Object> z=map(raw);String n=s(z,"name","");cs.put(n,container(n,i(z,"id",1000),s(z,"parent","object")));}
    for(Object raw:list(x.get("items"))){Map<String,Object> z=map(raw);String key=s(z,"key","");zombie.inventory.InventoryItem item=new zombie.inventory.InventoryItem(i(z,"id",0),key);items.put(key,item);if(z.containsKey("owner")){Object c=cs.get(s(z,"owner",""));item.container=(zombie.inventory.ItemContainer)c;((List<Object>)get(c,"items")).add(item);}}
    for(Object raw:list(x.get("containers"))){Map<String,Object> z=map(raw);if(z.containsKey("containing"))put(cs.get(s(z,"name","")),"containingItem",items.get(s(z,"containing","")));}
    zombie.iso.IsoWorld.instance.currentCell=x.containsKey("current_cell")&&!b(x,"current_cell")?null:new zombie.iso.IsoCell();List<Object> states=new ArrayList<>();
    for(Object raw:list(x.get("ops"))){Map<String,Object> z=map(raw);Object c=cs.get(s(z,"container",""));zombie.inventory.InventoryItem item=z.get("item")==null?null:items.get(s(z,"item",""));oracle.Events.values.clear();Object result=null;
      if(s(z,"op","").equals("add"))result=call(c,"AddItem",new Class<?>[]{zombie.inventory.InventoryItem.class},item);else call(c,"Remove",new Class<?>[]{zombie.inventory.InventoryItem.class},item);
      List<Object> containers=new ArrayList<>(),owners=new ArrayList<>();for(var pair:cs.entrySet()){List<String> keys=new ArrayList<>();for(Object it:(List<Object>)get(pair.getValue(),"items"))keys.add(((zombie.inventory.InventoryItem)it).key);containers.add(obj("name",pair.getKey(),"items",keys,"dirty",get(pair.getValue(),"dirty"),"draw_dirty",get(pair.getValue(),"drawDirty")));}
      for(var pair:items.entrySet())owners.add(obj("key",pair.getKey(),"owner",pair.getValue().container==null?null:pair.getValue().container.oracleName));
      states.add(obj("result",result==null?null:((zombie.inventory.InventoryItem)result).key,"containers",containers,"owners",owners,"events",new ArrayList<>(oracle.Events.values)));
    }return obj("states",states);
  }

  static Object evaluate(String family,Map<String,Object>x)throws Exception{return switch(family){
    case "numeric"->numeric(x);case "random"->random(x);case "string_stream","string_buffer"->stringCodec(family,x);
    case "cent"->obj("value",hf((Float)invoke(cls("zombie.inventory.ItemContainer"),"floatingPointCorrection",f(s(x,"value","00000000")))));
    case "capacity"->capacity(x,false);case "effective_capacity"->capacity(x,true);case "base_action"->baseAction(x);
    case "thermal_action"->thermal(x,false);case "body_multiplier"->thermal(x,true);case "net_action"->netAction(x);
    case "time_multiplier"->gameTime(x);
    case "stats_trace"->stats(x);
    case "stat_definitions"->statDefinitions();
    case "item_use"->itemUse(x);
    case "lua_action"->luaAction(x);case "net_duration"->netDuration(x);
    case "inventory_trace"->inventory(x);default->throw new IllegalArgumentException("bad family "+family);};}
  public static void main(String[]args)throws Exception{
    BufferedReader reader=new BufferedReader(new InputStreamReader(System.in,java.nio.charset.StandardCharsets.UTF_8));String line;
    while((line=reader.readLine())!=null){try{Map<String,Object> vector=map(new Json(line).parse());Object expected=evaluate(s(vector,"family",""),map(vector.get("input")));System.out.println(encode(obj("expected",expected)));}catch(Throwable e){Throwable c=cause(e);System.out.println(encode(obj("oracle_error",c.getClass().getName(),"message",String.valueOf(c.getMessage()))));c.printStackTrace(System.err);}}
  }

  static String encode(Object x){if(x==null)return "null";if(x instanceof String){StringBuilder s=new StringBuilder("\"");for(char c:((String)x).toCharArray()){switch(c){case '"'->s.append("\\\"");case '\\'->s.append("\\\\");case '\n'->s.append("\\n");case '\r'->s.append("\\r");case '\t'->s.append("\\t");default->{if(c<32)s.append(String.format("\\u%04x",(int)c));else s.append(c);}}}return s.append('"').toString();}if(x instanceof Map){List<String> out=new ArrayList<>();for(Object entry:((Map<?,?>)x).entrySet()){var e=(Map.Entry<?,?>)entry;out.add(encode(e.getKey())+":"+encode(e.getValue()));}return "{"+String.join(",",out)+"}";}if(x instanceof Iterable){List<String> out=new ArrayList<>();for(Object e:(Iterable<?>)x)out.add(encode(e));return "["+String.join(",",out)+"]";}return x.toString();}
  static class Json{
    String s;int p;Json(String text){s=text;}void ws(){while(p<s.length()&&Character.isWhitespace(s.charAt(p)))p++;}Object parse(){ws();char c=s.charAt(p);if(c=='{'){p++;Map<String,Object> m=obj();ws();if(s.charAt(p)=='}'){p++;return m;}do{String k=(String)parse();ws();p++;m.put(k,parse());ws();}while(s.charAt(p++)==',');return m;}if(c=='['){p++;List<Object>a=new ArrayList<>();ws();if(s.charAt(p)==']'){p++;return a;}do{a.add(parse());ws();}while(s.charAt(p++)==',');return a;}if(c=='"'){p++;StringBuilder b=new StringBuilder();while(s.charAt(p)!='"'){char q=s.charAt(p++);if(q=='\\'){q=s.charAt(p++);switch(q){case 'n'->q='\n';case 'r'->q='\r';case 't'->q='\t';case 'b'->q='\b';case 'f'->q='\f';case 'u'->{q=(char)Integer.parseInt(s.substring(p,p+4),16);p+=4;}}}b.append(q);}p++;return b.toString();}for(String k:new String[]{"true","false","null"})if(s.startsWith(k,p)){p+=k.length();return k.equals("null")?null:k.equals("true");}int st=p;while(p<s.length()&&"-+0123456789.eE".indexOf(s.charAt(p))>=0)p++;String n=s.substring(st,p);return n.contains(".")||n.contains("e")||n.contains("E")?Double.valueOf(n):(Object)Long.valueOf(n);}
  }
}
