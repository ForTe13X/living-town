import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Random;

/** Invoke the installed enclosure parameter on small generated floor plans, with real squares and chunks. */
public final class InteriorSoundProbe {
    private static final int SIDE = 18;
    private static final int CENTER = 9 * SIDE + 9;
    private static final String[] CARDINAL = {"N", "E", "S", "W"};
    private static final int[] DX = {0, 1, 0, -1};
    private static final int[] DY = {-1, 0, 1, 0};
    private final Class<?> cellType = Class.forName("zombie.iso.IsoCell");
    private final Class<?> chunkType = Class.forName("zombie.iso.IsoChunk");
    private final Class<?> mapType = Class.forName("zombie.iso.IsoChunkMap");
    private final Class<?> tileType = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> roomType = Class.forName("zombie.iso.areas.IsoRoom");
    private final Class<?> flags = Class.forName("zombie.iso.SpriteDetails.IsoFlagType");
    private final Class<?> dirs = Class.forName("zombie.iso.IsoDirections");
    private final Object cell = cellType.getConstructor(int.class, int.class).newInstance(64, 64);
    private final Object map = cellType.getMethod("getChunkMap", int.class).invoke(cell, 0);
    private final Object room = roomType.getConstructor().newInstance();
    private final Object corner = flags.getField("WallNW").get(null);
    private final Object[] points = new Object[SIDE * SIDE];
    private final Object[] properties = new Object[points.length];
    private final Class<?> props = Class.forName("zombie.core.properties.PropertyContainer");
    private final Method set = props.getMethod("set", flags), unset = props.getMethod("unset", flags);
    private final Method put = mapType.getMethod("setGridSquare", tileType, int.class, int.class, int.class);
    private final Method get = mapType.getMethod("getGridSquare", int.class, int.class, int.class);
    private final Object parameter = Class.forName("zombie.audio.parameters.ParameterInside").getConstructor().newInstance();
    private final Method fraction = parameter.getClass().getDeclaredMethod("calculateInsideFraction", int.class, tileType);
    private final Class<?> acoustic = Class.forName("zombie.audio.FMODAmbientWallLevelData");
    private final Method exterior = acoustic.getMethod("isOutside", tileType);
    private final Method north = acoustic.getMethod("passesSoundNorth", tileType, boolean.class);
    private final Method west = acoustic.getMethod("passesSoundWest", tileType, boolean.class);
    private final int x0, y0;

    private InteriorSoundProbe() throws ReflectiveOperationException {
        Class<?> world = Class.forName("zombie.iso.IsoWorld");
        world.getField("currentCell").set(world.getField("instance").get(null), cell);
        int grid = mapType.getField("chunkGridWidth").getInt(null);
        int stride = mapType.getField("CHUNK_SIZE_IN_SQUARES").getInt(null);
        int minX = (int)mapType.getMethod("getWorldXMinTiles").invoke(map);
        int minY = (int)mapType.getMethod("getWorldYMinTiles").invoke(map);
        int first = grid / 2 - 1;
        x0 = minX + first * stride;
        y0 = minY + first * stride;
        Object chunks = mapType.getMethod("getChunks").invoke(map);
        for (int cy = first; cy <= first + (SIDE - 1) / stride; cy++) {
            for (int cx = first; cx <= first + (SIDE - 1) / stride; cx++) {
                Object chunk = chunkType.getConstructor(cellType).newInstance(cell);
                chunkType.getField("loaded").setBoolean(chunk, true);
                chunkType.getField("wx").setInt(chunk, minX / stride + cx);
                chunkType.getField("wy").setInt(chunk, minY / stride + cy);
                Array.set(chunks, cy * grid + cx, chunk);
            }
        }
        var squareCtor = tileType.getConstructor(cellType, Class.forName("zombie.iso.SliceY"),
                int.class, int.class, int.class);
        for (int i = 0; i < points.length; i++) {
            points[i] = squareCtor.newInstance(cell, null, x0 + i % SIDE, y0 + i / SIDE, 0);
            properties[i] = tileType.getMethod("getProperties").invoke(points[i]);
            tileType.getField("roomId").setLong(points[i], 1);
            tileType.getMethod("setRoom", roomType).invoke(points[i], room);
        }
        fraction.setAccessible(true);
    }

    private int observedMask(Object tile) throws ReflectiveOperationException {
        if (tile == null) return 0;
        int value = (boolean) exterior.invoke(null, tile) ? 2 : 1;
        if ((boolean) north.invoke(null, tile, false)) value |= 4;
        if ((boolean) west.invoke(null, tile, false)) value |= 8;
        return value;
    }

    private void observation(int id, int[] mask) throws ReflectiveOperationException {
        Method link = tileType.getMethod("setAdjacentSquare", dirs, tileType);
        Field roomId = tileType.getField("roomId");
        StringBuilder encoded = new StringBuilder(points.length);
        for (int i = 0; i < points.length; i++) {
            int x = i % SIDE, y = i / SIDE;
            Object tile = mask[i] == 0 ? null : points[i];
            put.invoke(map, tile, x0 + x, y0 + y, 0);
            if (get.invoke(map, x0 + x, y0 + y, 0) != tile) {
                throw new IllegalStateException("Unloaded probe chunk");
            }
            roomId.setLong(points[i], (mask[i] & 1) != 0 ? 1 : -1);
            Method changeWall = (mask[i] & 12) == 0 ? set : unset;
            changeWall.invoke(properties[i], corner);
            for (int d = 0; d < CARDINAL.length; d++) {
                int nx = x + DX[d], ny = y + DY[d];
                Object neighbor = null;
                if (nx >= 0 && ny >= 0 && nx < SIDE && ny < SIDE && mask[ny * SIDE + nx] != 0) {
                    neighbor = points[ny * SIDE + nx];
                }
                link.invoke(points[i], dirs.getField(CARDINAL[d]).get(null), neighbor);
            }
            int observed = observedMask(tile);
            if (observed != mask[i]) throw new IllegalStateException("Unexpected fixture acoustics");
            encoded.append(Character.forDigit(observed, 16));
        }
        Object listener = mask[CENTER] == 0 ? null : points[CENTER];
        float result = (float) fraction.invoke(parameter, 0, listener);
        System.out.printf("{\"family\":\"interior_sound\",\"case\":\"enclosure-%04d\", "
            + "\"input\":{\"grid\":\"%s\"},\"expected\":{\"fraction\":\"%08x\"}}%n",
            id, encoded, Float.floatToRawIntBits(result));
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        BuildingDistanceProbe.initialize();
        InteriorSoundProbe probe = new InteriorSoundProbe();
        Random fixtures = new Random(0x31cabaL);
        for (int id = 0; id < 160; id++) {
            int[] grid = new int[SIDE * SIDE];
            int halfWidth = 1 + id % 8, halfDepth = 1 + (id / 8) % 8;
            for (int i = 0; i < grid.length; i++) {
                int dx = i % SIDE - 9, dy = i / SIDE - 9;
                boolean inside = Math.abs(dx) <= halfWidth && Math.abs(dy) <= halfDepth;
                if (id >= 80 && dx != 0 && dy != 0 && fixtures.nextInt(11) == 0) inside = !inside;
                boolean block = id % 8 == 0 || fixtures.nextInt(4) < id % 4;
                grid[i] = (inside ? 1 : 2) | (block ? 0 : 12);
                if (id >= 128 && fixtures.nextInt(9) == 0) grid[i] = 0;
            }
            if (id == 158) grid[CENTER] = 2;
            if (id == 159) grid[CENTER] = 0;
            probe.observation(id, grid);
        }
    }
}
