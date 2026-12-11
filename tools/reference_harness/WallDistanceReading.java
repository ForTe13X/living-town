import java.lang.reflect.Method;
import java.util.StringJoiner;

/** Record the installed spatial query and the directional hits it actually used. */
final class WallDistanceReading {
    private final Class<?> square = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> chunk = Class.forName("zombie.iso.IsoChunk");
    private final Class<?> nearest = Class.forName("zombie.iso.NearestWalls");
    private final Method result = nearest.getMethod("ClosestWallDistance", square, boolean.class);
    private final Method outside = square.getMethod("isOutside");
    private final Method[] rays = new Method[4];

    WallDistanceReading() throws ReflectiveOperationException {
        String[] names = {"West", "East", "North", "South"};
        for (int i = 0; i < names.length; i++) {
            rays[i] = nearest.getDeclaredMethod("getNearestWall" + names[i], chunk,
                    int.class, int.class, int.class, boolean.class);
            rays[i].setAccessible(true);
        }
    }

    String sample(String id, Object tile, boolean facade) throws ReflectiveOperationException {
        Object owner = tile == null ? null : square.getField("chunk").get(tile);
        boolean isOutside = tile != null && (boolean) outside.invoke(tile);
        int actual = (int) result.invoke(null, tile, facade);
        StringJoiner gaps = new StringJoiner(",", "[", "]");
        for (int i = 0; i < rays.length; i++) {
            if (owner == null) {
                gaps.add("null");
                continue;
            }
            int x = square.getField("x").getInt(tile), y = square.getField("y").getInt(tile);
            int z = square.getField("z").getInt(tile);
            int hit = (int) rays[i].invoke(null, owner, x, y, z, facade);
            int here = i < 2 ? x : y;
            gaps.add(hit == -1 ? "null" : Integer.toString(i % 2 == 0 ? here - hit : hit - here - 1));
        }
        return String.format("{\"family\":\"wall_distance\",\"case\":\"%s\","
                + "\"input\":{\"gaps\":%s,\"outside\":%b,\"exterior_only\":%b},"
                + "\"expected\":{\"value\":%d}}", id, gaps, isOutside, facade, actual);
    }
}
