import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;

/** Sample an actual listener and the directional acoustic properties of its loaded surroundings. */
final class LiveInteriorSound {
    private final Class<?> squareType = Class.forName("zombie.iso.IsoGridSquare");
    private final Class<?> listenerType = Class.forName("zombie.characters.IsoGameCharacter");
    private final Class<?> sound = Class.forName("zombie.audio.FMODAmbientWallLevelData");
    private final Method listener = Class.forName("zombie.audio.FMODParameterUtils").getMethod("getFirstListener");
    private final Method square = listenerType.getMethod("getCurrentSquare");
    private final Method getX = squareType.getMethod("getX");
    private final Method getY = squareType.getMethod("getY");
    private final Method getZ = squareType.getMethod("getZ");
    private final Method inRoom = squareType.getMethod("isInARoom");
    private final Method exteriorTile = squareType.getMethod("isOutside");
    private final Method blocksRain = squareType.getMethod("hasRainBlockingTile");
    private final Method outside = sound.getMethod("isOutside", squareType);
    private final Method north = sound.getMethod("passesSoundNorth", squareType, boolean.class);
    private final Method west = sound.getMethod("passesSoundWest", squareType, boolean.class);
    private final Method at = Class.forName("zombie.iso.IsoChunkMap").getMethod("getGridSquare", int.class, int.class, int.class);
    private final Method chunkMap = Class.forName("zombie.iso.IsoCell").getMethod("getChunkMap", int.class);
    private final Object parameter = Class.forName("zombie.audio.parameters.ParameterInside").getConstructor().newInstance();
    private final Object sizeParameter = Class.forName("zombie.audio.parameters.ParameterRoomSize").getConstructor().newInstance();
    private final Method fraction = parameter.getClass().getDeclaredMethod("calculateInsideFraction", int.class, squareType);
    private final Path output;
    private final WallDistanceReading wallDistance = new WallDistanceReading();
    private final LiveFootstepSurface footsteps = new LiveFootstepSurface();
    private String previous = "";
    private int sequence;

    LiveInteriorSound(Path output) throws ReflectiveOperationException {
        this.output = output;
        fraction.setAccessible(true);
    }

    void sample() throws Exception {
        Object actor = listener.invoke(null);
        if (actor == null) return;
        Object start = square.invoke(actor);
        if (start == null) return;
        int x = (int)getX.invoke(start), y = (int)getY.invoke(start), z = (int)getZ.invoke(start);
        int index = (int)actor.getClass().getMethod("getIndex").invoke(actor);
        Class<?> world = Class.forName("zombie.iso.IsoWorld");
        Object cell = world.getField("currentCell").get(world.getField("instance").get(null));
        Object map = chunkMap.invoke(cell, index);
        // Sixteen by sixteen search window, plus the neighbors needed to sample exposed edges.
        StringBuilder grid = new StringBuilder(18 * 18);
        for (int dy = -9; dy <= 8; dy++) {
            for (int dx = -9; dx <= 8; dx++) {
                Object tile = at.invoke(map, x + dx, y + dy, z);
                int mask = 0;
                if (tile != null) {
                    mask = (boolean)outside.invoke(null, tile) ? 2 : 1;
                    if ((boolean)north.invoke(null, tile, false)) mask |= 4;
                    if ((boolean)west.invoke(null, tile, false)) mask |= 8;
                }
                grid.append(Character.forDigit(mask, 16));
            }
        }
        String key = x + "," + y + "," + z + ":" + grid;
        if (previous.equals(key)) return;
        float exact = (float)fraction.invoke(parameter, index, start);
        float active = (float)parameter.getClass().getMethod("calculateCurrentValue").invoke(parameter);
        float size = (float)sizeParameter.getClass().getMethod("calculateCurrentValue").invoke(sizeParameter);
        Object room = squareType.getMethod("getRoom").invoke(start);
        String label = room == null ? "outdoor" : (String)room.getClass().getMethod("getName").invoke(room);
        Object owner = squareType.getField("chunk").get(start);
        int maxZ = (int)owner.getClass().getMethod("getMaxLevel").invoke(owner);
        int overhead = Integer.MIN_VALUE;
        for (int level = z + 1; level <= maxZ; level++) {
            Object higher = at.invoke(map, x, y, level);
            if (higher != null && (boolean)blocksRain.invoke(higher)) { overhead = level; break; }
        }
        String line = String.format("{\"family\":\"interior_sound\",\"case\":\"listener-%03d\","
            + "\"at\":[%d,%d,%d],\"room\":\"%s\",\"listener_bits\":\"%08x\",\"room_size_bits\":\"%08x\","
            + "\"in_room\":%b,\"exterior_flag\":%b,\"have_roof\":%b,\"first_overhead_blocker\":%s,"
            + "\"input\":{\"grid\":\"%s\"},\"expected\":{\"fraction\":\"%08x\"}}%n",
            ++sequence, x, y, z, label.replace("\\","\\\\").replace("\"","\\\""), Float.floatToRawIntBits(active),
            Float.floatToRawIntBits(size), inRoom.invoke(start), exteriorTile.invoke(start),
            squareType.getField("haveRoof").getBoolean(start),
            overhead == Integer.MIN_VALUE ? "null" : Integer.toString(overhead), grid, Float.floatToRawIntBits(exact));
        Files.writeString(output, line, StandardOpenOption.CREATE, StandardOpenOption.APPEND);
        Path wallFile = output.resolveSibling("wall-distances.jsonl");
        for (boolean facade : new boolean[]{false, true}) {
            String id = String.format("live-%04d-%s", sequence, facade ? "facade" : "all");
            String reading = wallDistance.sample(id, start, facade);
            String located = String.format("{\"at\":[%d,%d,%d],\"listener_sequence\":%d,", x, y, z, sequence);
            Files.writeString(wallFile, located + reading.substring(1) + System.lineSeparator(),
                    StandardOpenOption.CREATE, StandardOpenOption.APPEND);
        }
        footsteps.write(output.resolveSibling("footstep-surfaces.jsonl"), actor, start, cell, x, y, z, sequence);
        previous = key;
    }
}
