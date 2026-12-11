import java.lang.reflect.Method;
import java.util.ArrayList;

/** Exercise compiled use and adjacency queries on small, synthetic room records. */
public class BuildingUseProbe {
    private static final Class<?> BUILDING;
    private static final Class<?> ROOM;
    private static final Class<?> RECT;
    private static final Method ADD;

    static {
        try {
            BUILDING = Class.forName("zombie.iso.BuildingDef");
            ROOM = Class.forName("zombie.iso.RoomDef");
            RECT = Class.forName("zombie.iso.RoomDef$RoomRect");
            ADD = ArrayList.class.getMethod("add", Object.class);
        } catch (ReflectiveOperationException e) {
            throw new ExceptionInInitializerError(e);
        }
    }

    private static Object building(String label, int x, int y, int z)
        throws ReflectiveOperationException {
        Object building = BUILDING.getConstructor().newInstance();
        Object room = ROOM.getConstructor(long.class, String.class).newInstance(1L, label);
        ROOM.getField("level").setInt(room, z);
        Object rectangle = RECT.getConstructor(int.class, int.class, int.class, int.class)
            .newInstance(x, y, 3, 3);
        ADD.invoke(ROOM.getMethod("getRects").invoke(room), rectangle);
        ROOM.getMethod("CalculateBounds").invoke(room);
        ADD.invoke(BUILDING.getMethod("getRooms").invoke(building), room);
        return building;
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        Class<?> platform = Class.forName("se.krka.kahlua.j2se.J2SEPlatform");
        Class.forName("zombie.Lua.LuaManager").getField("platform").set(null, platform.getConstructor().newInstance());
        Class<?> random = Class.forName("zombie.core.random.RandStandard");
        random.getMethod("init").invoke(random.getField("INSTANCE").get(null));
        Object first = building("bedroom", 0, 0, 0);
        String[] labels = {"bedroom", "Bedroom", "kidsbedroom", "kitchen", "bedroom", "bedroom", "bedroom"};
        int[][] points = {{0,0,0}, {3,0,0}, {3,3,0}, {4,0,0}, {3,0,1}, {0,0,1}, {1,1,0}};
        Method use = BUILDING.getMethod("isResidential");
        Method adjacent = BUILDING.getMethod("isAdjacent", BUILDING);
        Method flattened = BUILDING.getMethod("isAdjacent", BUILDING, boolean.class);
        System.out.println("label,x,y,level,is_residential,adjacent_default,adjacent_across_levels");
        for (int i = 0; i < labels.length; i++) {
            int[] p = points[i];
            Object other = building(labels[i], p[0], p[1], p[2]);
            System.out.printf("%s,%d,%d,%d,%s,%s,%s%n", labels[i], p[0], p[1], p[2],
                use.invoke(other), adjacent.invoke(first, other), flattened.invoke(first, other, true));
        }
    }
}
