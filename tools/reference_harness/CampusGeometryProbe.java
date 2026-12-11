import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Run rectangle observations against an unmodified, locally installed game jar. */
public class CampusGeometryProbe {
    static Class<?> roomType, rectType, buildingType;
    static final List<Object> rooms = new ArrayList<>();
    static Object building;
    static int number(String[] fields, int i) { return Integer.parseInt(fields[i]); }
    static Object call(Object target, String name, int... args) throws ReflectiveOperationException {
        Class<?>[] types = new Class<?>[args.length];
        Arrays.fill(types, int.class);
        Method method = target.getClass().getMethod(name, types);
        return method.invoke(target, Arrays.stream(args).boxed().toArray());
    }
    static List<?> rectangles(Object room) throws ReflectiveOperationException {
        return (List<?>)call(room, "getRects");
    }
    static void add(Object list, Object value) throws ReflectiveOperationException {
        ArrayList.class.getMethod("add",Object.class).invoke(list,value);
    }
    static String bounds(Object obj) throws ReflectiveOperationException {
        return call(obj,"getX")+","+call(obj,"getY")+","+call(obj,"getX2")+","+call(obj,"getY2");
    }
    static void room(String[] f) throws ReflectiveOperationException {
        Object r = roomType.getConstructor(long.class,String.class).newInstance((long)rooms.size()+1,f[1]);
        roomType.getField("level").setInt(r,number(f,2));
        roomType.getMethod("setBuilding",buildingType).invoke(r,building);
        for (int i=4;i<f.length;i+=4) {
            Object rect = rectType.getConstructor(int.class,int.class,int.class,int.class)
                    .newInstance(number(f,i),number(f,i+1),number(f,i+2),number(f,i+3));
            add(rectangles(r),rect);
        }
        call(r,"CalculateBounds");
        rooms.add(r);
        add(call(building,f[3].equals("outside") ? "getEmptyOutside" : "getRooms"),r);
    }
    static int union(Object obj, boolean isBuilding, int z) throws ReflectiveOperationException {
        int total=0;
        int[] extent = Arrays.stream(bounds(obj).split(",")).mapToInt(Integer::parseInt).toArray();
        for (int x=extent[0];x<extent[2];x++) {
            for (int y=extent[1];y<extent[3];y++) {
                boolean in = isBuilding ? (boolean)call(obj,"containsXYZ",x,y,z) : (boolean)call(obj,"contains",x,y);
                if (in) total++;
            }
        }
        return total;
    }
    static Object measure(String[] f) throws ReflectiveOperationException {
        String op=f[2];
        int i=number(f,3);
        Object r=i<0 ? building : rooms.get(i);
        switch (op) {
            case "bounds": return bounds(r);
            case "listed_area": return call(r,"getArea");
            case "union": return union(r,i<0,number(f,4));
            case "contains": return call(r,"contains",number(f,4),number(f,5));
            case "inside": return call(r,i<0?"containsXYZ":"isInside",number(f,4),number(f,5),number(f,6));
            case "rect_index":
                return rectangles(r).indexOf(call(r,"getRoomRect",number(f,4),number(f,5),number(f,6)));
            case "intersects":
                return i<0?call(r,"intersects",number(f,4),number(f,5),number(f,6),number(f,7),number(f,8))
                    :call(r,"intersects",number(f,4),number(f,5),number(f,6),number(f,7));
            case "adjacent": return call(r,"isAdjacent",number(f,4),number(f,5),number(f,6),number(f,7));
            case "overlap_bits":
                float value=(float)call(r,"getAreaOverlapping",number(f,4),number(f,5),number(f,6),number(f,7));
                return Integer.toUnsignedString(Float.floatToRawIntBits(value));
            default: throw new IllegalArgumentException(op);
        }
    }
    public static void main(String[] args) throws Exception {
        Class<?> lua=Class.forName("se.krka.kahlua.j2se.J2SEPlatform");
        Class.forName("zombie.Lua.LuaManager").getField("platform").set(null,lua.getConstructor().newInstance());
        Class<?> random=Class.forName("zombie.core.random.RandStandard");
        random.getMethod("init").invoke(random.getField("INSTANCE").get(null));
        roomType=Class.forName("zombie.iso.RoomDef");
        rectType=Class.forName("zombie.iso.RoomDef$RoomRect");
        buildingType=Class.forName("zombie.iso.BuildingDef");
        building=buildingType.getConstructor().newInstance();
        BufferedReader input=new BufferedReader(new InputStreamReader(System.in));
        String line;
        while ((line=input.readLine())!=null) {
            String[] fields=line.split(" ");
            switch (fields[0]) {
                case "ROOM": room(fields); break;
                case "BUILD": buildingType.getMethod("CalculateBounds",ArrayList.class).invoke(building,new ArrayList<>()); break;
                case "Q": System.out.println("OBS "+fields[1]+" "+measure(fields)); break;
                default: throw new IllegalArgumentException(line);
            }
        }
    }
}

