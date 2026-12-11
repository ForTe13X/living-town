import java.lang.reflect.Array;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;

/** Exercise wall-distance parameters across rooms, passage edges and adjoining eight-tile chunks. */
public final class WallDistanceProbe {
    private static final int SIDE = 40;
    private final Class<?> cellType = Class.forName("zombie.iso.IsoCell");
    private final Class<?> mapType = Class.forName("zombie.iso.IsoChunkMap");
    private final Class<?> chunkType = Class.forName("zombie.iso.IsoChunk");
    private final Class<?> sq = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> flags = Class.forName("zombie.iso.SpriteDetails.IsoFlagType");
    private final Class<?> dirs = Class.forName("zombie.iso.IsoDirections");
    private final Class<?> roomType = Class.forName("zombie.iso.areas.IsoRoom");
    private final Class<?> props = Class.forName("zombie.core.properties.PropertyContainer");
    private final Object cell = cellType.getConstructor(int.class, int.class).newInstance(64, 64);
    private final Object room = roomType.getConstructor().newInstance();
    private final Object[] tiles = new Object[SIDE * SIDE], properties = new Object[tiles.length];
    private final Object[] kinds = new Object[6];
    private final Method set = props.getMethod("set", flags), unset = props.getMethod("unset", flags);
    private final Method invalidate = Class.forName("zombie.iso.NearestWalls").getMethod("chunkLoaded", chunkType);
    private final List<Object> chunks = new ArrayList<>();
    private final WallDistanceReading read = new WallDistanceReading();
    private int count;

    private WallDistanceProbe() throws ReflectiveOperationException {
        Class<?> world = Class.forName("zombie.iso.IsoWorld");
        world.getField("currentCell").set(world.getField("instance").get(null), cell);
        Class<?> regions = Class.forName("zombie.iso.areas.isoregion.IsoRegions");
        var root = regions.getDeclaredField("dataRoot");
        root.setAccessible(true);
        root.set(null, Class.forName("zombie.iso.areas.isoregion.data.DataRoot").getConstructor().newInstance());
        Object map = cellType.getMethod("getChunkMap", int.class).invoke(cell, 0);
        mapType.getField("worldX").setInt(map, 40);
        mapType.getField("worldY").setInt(map, 40);
        int grid = mapType.getField("chunkGridWidth").getInt(null);
        int stride = mapType.getField("CHUNK_SIZE_IN_SQUARES").getInt(null);
        if (stride != 8 || grid < 5) throw new AssertionError("Unexpected reference chunk dimensions");
        int gx = (int) mapType.getMethod("getWorldXMin").invoke(map);
        int gy = (int) mapType.getMethod("getWorldYMin").invoke(map);
        int first = (grid - 5) / 2;
        var makeSquare = sq.getConstructor(cellType, Class.forName("zombie.iso.SliceY"), int.class, int.class, int.class);
        var put = chunkType.getMethod("setSquare", int.class, int.class, int.class, sq);
        Object slots = mapType.getMethod("getChunks").invoke(map);
        String[] labels = {"WallW", "WallN", "DoorWallW", "WindowN", "WallNW", "exterior"};
        for (int i = 0; i < labels.length; i++) kinds[i] = flags.getField(labels[i]).get(null);
        for (int cy = 0; cy < 5; cy++) {
            for (int cx = 0; cx < 5; cx++) {
                Object chunk = chunkType.getConstructor(cellType).newInstance(cell);
                chunks.add(chunk);
                int wx = gx + first + cx, wy = gy + first + cy;
                chunkType.getField("wx").setInt(chunk, wx);
                chunkType.getField("wy").setInt(chunk, wy);
                chunkType.getField("loaded").setBoolean(chunk, true);
                Array.set(slots, (cy + first) * grid + cx + first, chunk);
                for (int ly = 0; ly < stride; ly++) {
                    for (int lx = 0; lx < stride; lx++) {
                        int index = (cy * stride + ly) * SIDE + cx * stride + lx;
                        Object tile = makeSquare.newInstance(cell, null, wx * stride + lx, wy * stride + ly, 0);
                        sq.getField("chunk").set(tile, chunk);
                        put.invoke(chunk, lx, ly, 0, tile);
                        tiles[index] = tile;
                        properties[index] = sq.getMethod("getProperties").invoke(tile);
                    }
                }
            }
        }
        var link = sq.getMethod("setAdjacentSquare", dirs, sq);
        for (int i = 0; i < tiles.length; i++) {
            if (i % SIDE != 0) link.invoke(tiles[i], dirs.getField("W").get(null), tiles[i-1]);
            if (i >= SIDE) link.invoke(tiles[i], dirs.getField("N").get(null), tiles[i-SIDE]);
        }
    }

    private void arrange(int layout) throws ReflectiveOperationException {
        for (int i = 0; i < tiles.length; i++) {
            int x = i % SIDE, y = i / SIDE;
            boolean indoor = 6 <= x && x < 31 && 8 <= y && y < 32;
            sq.getField("roomId").setLong(tiles[i], indoor ? 1L : -1L);
            sq.getMethod("setRoom", roomType).invoke(tiles[i], indoor ? room : null);
            for (Object kind : kinds) unset.invoke(properties[i], kind);
            // The last layout also marks squares inside the room rectangle as exterior.
            if (!indoor || layout == 7) set.invoke(properties[i], kinds[5]);
            if (layout > 0 && x == 6) set.invoke(properties[i], kinds[0]);
            if (layout > 1 && x == 31) set.invoke(properties[i], kinds[2]);
            if (layout > 2 && y == 8) set.invoke(properties[i], kinds[1]);
            if (layout > 3 && y == 32) set.invoke(properties[i], kinds[3]);
            if (layout > 4 && x == 16 && y < 31) set.invoke(properties[i], kinds[2]);
            if (layout > 5 && x >= 8 && x < 32 && y == 17) set.invoke(properties[i], kinds[1]);
            if (layout == 7 && (x + y * 3) % 19 == 0) set.invoke(properties[i], kinds[4]);
        }
        for (Object chunk : chunks) invalidate.invoke(null, chunk);
    }

    private void observe(Object point) throws ReflectiveOperationException {
        for (boolean facade : new boolean[]{false, true}) {
            System.out.println(read.sample(String.format("wall-%05d", ++count), point, facade));
        }
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        WallDistanceProbe p = new WallDistanceProbe();
        p.observe(null);
        p.observe(p.sq.getConstructor(p.cellType, Class.forName("zombie.iso.SliceY"),
                int.class, int.class, int.class).newInstance(p.cell, null, 1, 1, 0));
        for (int layout = 0; layout < 8; layout++) {
            p.arrange(layout);
            for (int y = 0; y < SIDE; y += 4) {
                for (int x = 0; x < SIDE; x += 3) p.observe(p.tiles[y * SIDE + x]);
            }
        }
    }
}
