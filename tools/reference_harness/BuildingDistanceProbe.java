import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.List;

/** Emit original JVM distance and output-vector bits for synthetic room groups. */
public final class BuildingDistanceProbe {
    private static final List<int[][][]> PLANS = List.of(
        new int[][][] {},
        new int[][][] {{}},
        new int[][][] {{{0, 0, 1, 1}}},
        new int[][][] {{{1, 2, 5, 3}}},
        new int[][][] {{{-3, -4, 5, 3}}},
        new int[][][] {{{-5, 0, 1, 5}, {-2, 2, 6, 1}}},
        new int[][][] {{{0, 0, 1, 1}, {1, 0, 3, 4}}},
        new int[][][] {{{1, 0, 3, 4}, {0, 0, 1, 1}}},
        new int[][][] {{{-5, -1, 2, 4}}, {}, {{-3, 2, 6, 3}}},
        new int[][][] {{{-3, 2, 6, 3}}, {{-5, -1, 2, 4}}},
        new int[][][] {{{9, 1, 1, 3}}, {{1, 1, 7, 5}, {1, 7, 5, 2}}}
    );
    private static final float[] POSITIONS = {
        -12.5f, -9.5f, -5.75f, -5f, -4.125f, -3.5f, -3f, -2.99f, -2.25f,
        -2f, -1.5f, -1f, -.75f, -.5f, -.125f, -0f, 0.1f, .49f, .5f,
        .75f, .99f, 1f, 1.01f, 1.5f, 1.75f, 2f, 2.125f, 2.5f, 3f,
        3.75f, 4f, 4.625f, 6.8f, 7f, 8.125f, 10.5f, Math.nextUp(10.5f), 15f
    };

    private final Class<?> buildingClass = Class.forName("zombie.iso.BuildingDef");
    private final Class<?> roomClass = Class.forName("zombie.iso.RoomDef");
    private final Class<?> vectorClass = Class.forName("org.joml.Vector2f");
    private final Constructor<?> rect = Class.forName("zombie.iso.RoomDef$RoomRect")
        .getConstructor(int.class, int.class, int.class, int.class);
    private final Constructor<?> vector = vectorClass.getConstructor(float.class, float.class);
    private final Method distance = buildingClass.getMethod("getClosestPoint", float.class,
        float.class, vectorClass);
    private final Field outX = vectorClass.getField("x"), outY = vectorClass.getField("y");

    BuildingDistanceProbe() throws ReflectiveOperationException {}

    Object building(int[][][] layout) throws ReflectiveOperationException {
        Object building = buildingClass.getConstructor().newInstance();
        Object rooms = buildingClass.getMethod("getRooms").invoke(building);
        Method add = List.class.getMethod("add", Object.class);
        for (int level = 0; level < layout.length; level++) {
            Object room = roomClass.getConstructor(long.class, String.class)
                .newInstance((long)level + 1, "probe");
            roomClass.getField("building").set(room, building);
            roomClass.getField("level").setInt(room, level);
            Object parts = roomClass.getMethod("getRects").invoke(room);
            for (int[] r : layout[level]) {
                add.invoke(parts, rect.newInstance(r[0], r[1], r[2], r[3]));
            }
            add.invoke(rooms, room);
        }
        return building;
    }

    static String bits(float value) {
        return String.format("%08x", Float.floatToRawIntBits(value));
    }

    private void sample(Object building, String roomJson, int id, float x, float y)
        throws ReflectiveOperationException {
        Object target = vector.newInstance(37.25f, -91.5f);
        float value = (float)distance.invoke(building, x, y, target);
        System.out.printf("{\"family\":\"building_distance\",\"case\":\"distance-%05d\","
            + "\"input\":{\"rooms\":%s,\"x\":\"%s\",\"y\":\"%s\","
            + "\"original\":[\"42150000\",\"c2b70000\"]},"
            + "\"expected\":{\"squared\":\"%s\",\"x\":\"%s\",\"y\":\"%s\"}}%n",
            id, roomJson, bits(x), bits(y), bits(value), bits(outX.getFloat(target)),
            bits(outY.getFloat(target)));
    }

    static void initialize() throws ReflectiveOperationException {
        Class<?> platform = Class.forName("se.krka.kahlua.j2se.J2SEPlatform");
        Class.forName("zombie.Lua.LuaManager").getField("platform")
            .set(null, platform.getConstructor().newInstance());
        Class<?> random = Class.forName("zombie.core.random.RandStandard");
        random.getMethod("init").invoke(random.getField("INSTANCE").get(null));
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        initialize();
        BuildingDistanceProbe probe = new BuildingDistanceProbe();
        int id = 0;
        for (int[][][] layout : PLANS) {
            Object building = probe.building(layout);
            String roomJson = Arrays.deepToString(layout).replace(" ", "");
            for (float x : POSITIONS) {
                for (float y : POSITIONS) {
                    probe.sample(building, roomJson, ++id, x, y);
                }
            }
        }
    }
}
