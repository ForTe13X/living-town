import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.List;

/** Trace direction and short-circuit order of the installed geometric edge dispatcher. */
public final class GridEdgeProbe {
    public static void main(String[] args) throws ReflectiveOperationException {
        Class<?> square = Class.forName("zombie.iso.IsoGridSquare");
        Class<?> predicate = Class.forName("zombie.util.lambda.TriPredicate");
        Class<?> lookup = Class.forName("zombie.iso.IsoGridSquare$GetSquare");
        Constructor<?> create = square.getConstructor(Class.forName("zombie.iso.IsoCell"),
            Class.forName("zombie.iso.SliceY"), int.class, int.class, int.class);
        Method query = square.getMethod("isEdgeElementTo", square, predicate, lookup);
        Object a = create.newInstance(null, null, 100, 100, 0);
        List<String> trace = new ArrayList<>();
        String[] hit = {""};
        Object callback = Proxy.newProxyInstance(predicate.getClassLoader(), new Class<?>[]{predicate},
            (proxy, method, values) -> {
                String edge = (values[0] == a ? "A." : "B.") + ((Enum<?>)values[1]).name();
                trace.add(edge);
                return edge.equals(hit[0]);
            });
        System.out.println("dx,dy,dz,query,hit,result,ordered_tests");
        for (int[] delta : new int[][]{{1,0,0},{-1,0,0},{0,1,0},{0,-1,0},
                {1,1,0},{-1,-1,0},{1,-1,0},{-1,1,0},{0,0,0},{2,0,0},{0,0,1},{1,0,1}}) {
            Object b = create.newInstance(null, null, 100+delta[0], 100+delta[1], delta[2]);
            for (boolean forward : new boolean[]{true, false}) {
                for (String target : new String[]{"none","A.EAST","B.WEST","A.NORTH","B.SOUTH"}) {
                    hit[0] = target;
                    trace.clear();
                    Object result = query.invoke(forward ? a : b, forward ? b : a, callback, null);
                    System.out.printf("%d,%d,%d,%s,%s,%s,%s%n",delta[0],delta[1],delta[2],
                        forward ? "AB" : "BA",target,result,String.join(" ",trace));
                }
            }
        }
    }
}
