import java.io.*;
import java.lang.reflect.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.jar.*;

/** Reflective transport: the installed Kahlua VM executes literal installed Lua. */
public class LuaOracle {
    static class IsolatedLoader extends URLClassLoader {
        final Path classes; final JarFile jar;
        IsolatedLoader(Path classes, Path jarPath) throws Exception {
            super(new URL[]{classes.toUri().toURL(), jarPath.toUri().toURL()}, ClassLoader.getPlatformClassLoader());
            this.classes=classes; this.jar=new JarFile(jarPath.toFile());
        }
        protected Class<?> findClass(String name) throws ClassNotFoundException {
            String entry=name.replace('.','/')+".class";
            try {
                Path file=classes.resolve(entry); byte[] bytes;
                if(Files.isRegularFile(file)) bytes=Files.readAllBytes(file);
                else { JarEntry item=jar.getJarEntry(entry); if(item==null)throw new ClassNotFoundException(name); try(InputStream in=jar.getInputStream(item)){bytes=in.readAllBytes();} }
                return defineClass(name,bytes,0,bytes.length);
            }catch(IOException e){throw new ClassNotFoundException(name,e);}
        }
    }
    static Object platform,environment,thread,exports;
    static Method newTable,rawset,rawget,call;
    static Object table() throws Exception{return newTable.invoke(platform);}
    static void set(Object t,Object key,Object value)throws Exception{rawset.invoke(t,key,value);}
    static Object get(Object t,Object key)throws Exception{return rawget.invoke(t,key);}
    static double f(String bits){return (double)Float.intBitsToFloat((int)Long.parseUnsignedLong(bits,16));}
    static double d(String bits){return Double.longBitsToDouble(Long.parseUnsignedLong(bits,16));}
    static String fbits(Object value){return String.format("%08x",Float.floatToRawIntBits(((Number)value).floatValue()));}
    static String dbits(Object value){return String.format("%016x",Double.doubleToRawLongBits(((Number)value).doubleValue()));}
    static String quote(String value){return "\""+value.replace("\\","\\\\").replace("\"","\\\"").replace("\n","\\n").replace("\r","\\r").replace("\t","\\t")+"\"";}
    static boolean bool(String value){return Boolean.parseBoolean(value);}
    static void init(Path jar,Path classes,Path source)throws Exception{
        IsolatedLoader loader=new IsolatedLoader(classes,jar);
        Class<?> platformClass=loader.loadClass("se.krka.kahlua.j2se.J2SEPlatform");
        Class<?> platformInterface=loader.loadClass("se.krka.kahlua.vm.Platform");
        Class<?> tableClass=loader.loadClass("se.krka.kahlua.vm.KahluaTable");
        Class<?> threadClass=loader.loadClass("se.krka.kahlua.vm.KahluaThread");
        platform=platformClass.getMethod("getInstance").invoke(null);
        environment=platformClass.getMethod("newEnvironment").invoke(platform);
        newTable=platformClass.getMethod("newTable");
        rawset=tableClass.getMethod("rawset",Object.class,Object.class);
        rawget=tableClass.getMethod("rawget",Object.class);
        thread=threadClass.getConstructor(platformInterface,tableClass).newInstance(platform,environment);
        threadClass.getField("debugOwnerThread").set(thread,Thread.currentThread());
        call=threadClass.getMethod("call",Object.class,Object[].class);
        Class<?> javaFunction=loader.loadClass("se.krka.kahlua.vm.JavaFunction");
        Object host=java.lang.reflect.Proxy.newProxyInstance(loader,new Class[]{javaFunction},(proxy,method,args)->{
            if(!method.getName().equals("call"))return null;
            Object frame=args[0]; Method frameGet=frame.getClass().getMethod("get",int.class);
            String mode=(String)frameGet.invoke(frame,0);
            float value=((Number)frameGet.invoke(frame,1)).floatValue();
            if(mode.equals("addClamp"))value=value+((Number)frameGet.invoke(frame,2)).floatValue();
            if(!mode.equals("narrow")){
                int offset=mode.equals("addClamp")?3:2;
                float min=((Number)frameGet.invoke(frame,offset)).floatValue();
                float max=((Number)frameGet.invoke(frame,offset+1)).floatValue();
                value=Math.max(min,Math.min(max,value));
            }
            return frame.getClass().getMethod("push",Object.class).invoke(frame,(Object)Double.valueOf(value));
        });
        set(environment,"hostFloat",host);
        Object closure=loader.loadClass("se.krka.kahlua.luaj.compiler.LuaCompiler").getMethod("loadstring",String.class,String.class,tableClass).invoke(null,Files.readString(source),"literal-reference-lua-with-explicit-host",environment);
        exports=call.invoke(thread,closure,new Object[0]);
    }
    static String run(String line)throws Exception{
        String[] p=line.split("\t",-1); Object input=table(); String function;
        if(p[0].equals("pain_duration")){
            function="pain"; set(input,"max_time",d(p[1]));set(input,"unhappy",Double.valueOf(p[2]));set(input,"drunk",Double.valueOf(p[3]));set(input,"ignore_hands",bool(p[4]));set(input,"temp_modifier",f(p[5]));
            Object pains=table();String[] values=p[6].split(",");for(int i=0;i<values.length;i++)set(pains,Double.valueOf(i+1),f(values[i]));set(input,"pains",pains);
        }else if(p[0].equals("drink_duration")){
            function="duration";set(input,"uses",d(p[1]));set(input,"instant",bool(p[2]));
        }else if(p[0].equals("drink")){
            function="drink";set(input,"uses",d(p[1]));set(input,"percentage",d(p[2]));String[] names={"thirst","poison","sickness","fluid"};for(int i=0;i<4;i++)set(input,names[i],f(p[3+i]));
            String[] flags={"owned","tainted","iron_gut","weak_stomach","server","stats_has_sickness"};for(int i=0;i<6;i++)set(input,flags[i],bool(p[7+i]));
        }else throw new IllegalArgumentException("Unknown family "+p[0]);
        Object result=call.invoke(thread,get(exports,function),new Object[]{input});
        if(!function.equals("drink"))return "{\"value\":"+quote(dbits(result))+"}";
        Object events=get(result,"events");StringJoiner eventText=new StringJoiner(",","[","]");
        for(int i=1;;i++){Object event=get(events,Double.valueOf(i));if(event==null)break;eventText.add(quote(event.toString()));}
        Object error=get(result,"error");
        if(error!=null && (bool(p[12]) || !bool(p[8]) || !error.toString().contains("Object tried to call nil in drink")))throw new IllegalStateException("Unexpected Lua error: "+error);
        String exception=error==null?"null":quote("missing_getSickness");
        return "{\"thirst\":"+quote(fbits(get(result,"thirst")))+",\"poison\":"+quote(fbits(get(result,"poison")))+",\"fluid\":"+quote(fbits(get(result,"fluid")))+",\"events\":"+eventText+",\"exception\":"+exception+",\"raw_error\":"+(error==null?"null":quote(error.toString()))+"}";
    }
    public static void main(String[] args)throws Exception{
        init(Path.of(args[0]),Path.of(args[1]),Path.of(args[2]));
        try(BufferedReader in=new BufferedReader(new InputStreamReader(System.in,StandardCharsets.UTF_8))){String line;while((line=in.readLine())!=null){System.out.println(run(line));}}
    }
}
