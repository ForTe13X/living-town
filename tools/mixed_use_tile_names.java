import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.Random;

/** Calls the installed lot loader's existing legacy sprite-name resolver. */
class MixedUseTileNames {
    public static void main(String[] args) throws Exception {
        Class<?> randomType = Class.forName("zombie.core.random.RandStandard");
        Object randomInstance = randomType.getField("INSTANCE").get(null);
        randomType.getMethod("init").invoke(randomInstance);
        var randomField = randomType.getSuperclass().getDeclaredField("rand");
        randomField.setAccessible(true);
        ((Random) randomField.get(randomInstance)).setSeed(0L);

        var fix = Class.forName("zombie.iso.IsoChunk").getMethod("Fix2x", String.class);
        try (var input = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8))) {
            String name;
            while ((name = input.readLine()) != null) {
                String fixed = (String) fix.invoke(null, name);
                if (!name.equals(fixed)) {
                    System.out.println(name + "\t" + fixed);
                }
            }
        }
    }
}
