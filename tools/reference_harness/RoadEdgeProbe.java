import java.lang.reflect.Constructor;
import java.util.List;

/** Query the installed game's road-edge geometry using original, synthetic endpoints. */
public class RoadEdgeProbe {
    private static int coord(Object vector, String axis) throws ReflectiveOperationException {
        return vector.getClass().getField(axis).getInt(vector);
    }

    private static void measure(Constructor<?> vector, Constructor<?> edge,
                                int x, int y, int u, int v) throws ReflectiveOperationException {
        Object from = vector.newInstance(x, y);
        Object to = vector.newInstance(u, v);
        Object observed = edge.newInstance(from, to, List.of(), 1.0);
        Class<?> type = observed.getClass();
        Object bend = type.getField("subnexus").get(observed);
        Object edgeA = type.getField("a").get(observed);
        Object edgeB = type.getField("b").get(observed);
        List<?> legs = (List<?>) type.getField("roads").get(observed);
        int total = 0;
        int zero = 0;
        if (legs.size() != 2) throw new AssertionError("Road edge does not have two legs");
        for (int i = 0; i < legs.size(); i++) {
            Object road = legs.get(i);
            Object a = road.getClass().getMethod("getA").invoke(road);
            Object b = road.getClass().getMethod("getB").invoke(road);
            int ax = coord(a, "x"), ay = coord(a, "y"), bx = coord(b, "x"), by = coord(b, "y");
            if (ax != bx && ay != by) throw new AssertionError("Oblique physical leg");
            int length = Math.abs(ax-bx) + Math.abs(ay-by);
            Object end = i == 0 ? edgeA : edgeB;
            if (!((a.equals(end) && b.equals(bend)) || (b.equals(end) && a.equals(bend)))) {
                throw new AssertionError("Physical leg does not join endpoint and bend");
            }
            total += length;
            if (length == 0) zero++;
        }
        if (total != Math.abs(x-u) + Math.abs(y-v)) throw new AssertionError("Unexpected length");
        System.out.printf("%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d,%d%n",
            x, y, u, v, coord(edgeA,"x"), coord(edgeA,"y"), coord(bend,"x"), coord(bend,"y"),
            coord(edgeB,"x"), coord(edgeB,"y"), legs.size(), zero, total);
    }

    public static void main(String[] args) throws ReflectiveOperationException {
        Class<?> vectorType = Class.forName("org.joml.Vector2i");
        Constructor<?> vector = vectorType.getConstructor(int.class, int.class);
        Constructor<?> edge = Class.forName("zombie.iso.worldgen.roads.RoadEdge")
            .getConstructor(vectorType, vectorType, List.class, double.class);
        System.out.println("from_x,from_y,to_x,to_y,edge_a_x,edge_a_y,bend_x,bend_y,edge_b_x,edge_b_y,legs,zero_legs,length");
        for (int[] pair : new int[][]{{12,8,44,24},{3,4,4,3},{-20,12,8,24},{16,4,16,27},{8,12,8,12}}) {
            measure(vector,edge,pair[0],pair[1],pair[2],pair[3]);
            measure(vector,edge,pair[2],pair[3],pair[0],pair[1]);
        }
    }
}
