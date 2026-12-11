import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.List;

/** Exercise the installed per-player render check on an isolated synthetic collapsed building. */
public final class BuildingBlackoutProbe {
    private final Class<?> cellType = Class.forName("zombie.iso.fboRenderChunk.FBORenderCell");
    private final Object render = cellType.getField("instance").get(null);
    private final Object frame = Class.forName("zombie.iso.IsoCamera").getField("frameState").get(null);
    private final Field cameraX = frame.getClass().getField("camCharacterX");
    private final Field cameraY = frame.getClass().getField("camCharacterY");
    private final Method check = cellType.getDeclaredMethod("checkBlackedOutBuildings",int.class);
    private final Object perPlayer = field(cellType,"perPlayerData").get(render);
    private final List<?> candidates;
    private final Object building;
    private final Method add = List.class.getMethod("add", Object.class);
    private int sequence;

    private static Field field(Class<?> type, String name) throws NoSuchFieldException {
        Field f = type.getDeclaredField(name);
        f.setAccessible(true);
        return f;
    }

    private BuildingBlackoutProbe() throws ReflectiveOperationException {
        Class<?> world = Class.forName("zombie.iso.IsoWorld");
        Object cell = Class.forName("zombie.iso.IsoCell").getConstructor(int.class,int.class)
            .newInstance(64,64);
        world.getField("currentCell").set(world.getField("instance").get(null),cell);
        Class<?> cutaways = Class.forName("zombie.iso.fboRenderChunk.FBORenderCutaways");
        candidates = (List<?>)cutaways.getMethod("getCollapsedBuildings")
            .invoke(cutaways.getMethod("getInstance").invoke(null));
        building = new BuildingDistanceProbe().building(new int[][][] {{{0,0,1,1}}});
        Field chunks = field(building.getClass(),"overlappedChunks");
        chunks.set(building,chunks.getType().getConstructor().newInstance());
        check.setAccessible(true);
    }

    private void observe(int player, boolean candidate, float x, float y)
        throws ReflectiveOperationException {
        Object data = Array.get(perPlayer,player);
        List<?> black = (List<?>)field(data.getClass(),"blackedOutBuildings").get(data);
        boolean prior = black.contains(building);
        candidates.clear();
        if (candidate) {
            add.invoke(candidates,building);
        }
        cameraX.setFloat(frame,x);
        cameraY.setFloat(frame,y);
        boolean changed = (boolean)check.invoke(render,player);
        System.out.printf("{\"family\":\"building_blackout\",\"case\":\"blackout-%03d\","
            + "\"input\":{\"rooms\":[[[0,0,1,1]]],\"x\":\"%s\",\"y\":\"%s\","
            + "\"candidate\":%b,\"previous\":%b,\"player\":%d},"
            + "\"expected\":{\"blacked\":%b,\"changed\":%b}}%n",
            ++sequence, BuildingDistanceProbe.bits(x), BuildingDistanceProbe.bits(y),
            candidate,prior,player,black.contains(building),changed);
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        BuildingDistanceProbe.initialize();
        BuildingBlackoutProbe probe = new BuildingBlackoutProbe();
        for (int player = 0; player < 4; player++) {
            for (float x : new float[]{.5f,Math.nextDown(10.5f),10.5f,Math.nextUp(10.5f),12f}) {
                probe.observe(player,true,x,.5f);
            }
            probe.observe(player,false,12f,.5f);
            probe.observe(player,false,12f,.5f);
            probe.observe(player,true,6.5f,8.5f);
            probe.observe(player,true,6.5f,Math.nextUp(8.5f));
            probe.observe(player,true,10.5f,.5f);
        }
    }
}
