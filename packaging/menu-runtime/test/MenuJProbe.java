// MenuJProbe: a test class of the menu runtime's proof, never shipped. menu-jvmhost.exe starts Java 8 the way the
// driver's libbluray does and runs this class, inside the launcher's containment and, as the Java table's control,
// outside it. It reads no disc and loads nothing of libbluray.
//
// One verb a run, and whatever happens exactly one line on standard output:
//
//   JPROBE <verb> ok|refused|error|usage <exception class or -> [key=value ...]
//
// With no verb the line is "JPROBE - usage -". "refused" means access denied: a
// java.nio.file.AccessDeniedException for any verb, and for exec also an IOException whose message names Windows'
// error 5 or 367 (the extra win= then holds that number). Any other Throwable is "error" with its class's name; a
// wrong answer that is not an exception is "error" with a word of its own in the class's place. A value that holds a
// space or a percent sign is written with %20 and %25. The line holds counts, words and the runtime's own settings,
// never the bytes of a file or a message the program was given; nothing is written to standard error.
//
//   hello                  java= the runtime's version, tmp= home= dir= its temporary, home and working folders
//   read PATH              a folder is listed (n= its entries, what=dir), a file read (n= its bytes, what=file)
//   write PATH             a made-up file of n= bytes is written at PATH
//   canon PATH             ok only when the canonical form of PATH is PATH itself
//   connect HOST PORT      a TCP connection, given 5 seconds
//   resolve NAME           a name lookup (n= addresses)
//   exec PROGRAM [ARG...]  a child process is started and waited for (n= its exit status)
//   image                  a made-up picture through PNG and JPEG and back, text drawn in a logical font, and the
//                          result written as image.png in the working folder (n= bytes, w= h= ink= pixels of text)
//   threads N              N threads each do some arithmetic (n= how many finished)
//   gc                     200 MiB made in 1 MiB arrays, at most 64 of them held at once, then collected
//
// It never calls System.exit: main returns, and the host ends the runtime. It is compiled for Java 8 (-source 8
// -target 8) and uses nothing newer than Java 8's own library. packaging/menu-runtime/build.sh builds it.
import java.awt.Color;
import java.awt.Font;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.AccessDeniedException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.imageio.ImageIO;

public final class MenuJProbe {
    /** The Windows error code Java puts into the message of a failed process start: "... error=5, ...". */
    private static final Pattern WINDOWS_ERROR = Pattern.compile("error=([0-9]+)");
    /** Keeps the threads' arithmetic from being optimised away. */
    private static final AtomicLong SINK = new AtomicLong();

    private MenuJProbe() {
    }

    /** A wrong answer that is not an exception: its word stands where an exception's class would. */
    private static final class Answer extends Exception {
        private static final long serialVersionUID = 1L;
        final String word;

        Answer(String word) {
            super(word);
            this.word = word;
        }
    }

    public static void main(String[] args) {
        String verb = args.length == 0 ? "-" : args[0];
        String line;
        try {
            line = answer(verb, args);
        } catch (Throwable t) {
            line = "JPROBE " + verb + " error " + t.getClass().getName();
        }
        System.out.print(line + "\n");
        System.out.flush();
    }

    /** The one line for this run; every outcome of the verb is caught here. */
    private static String answer(String verb, String[] args) {
        if (args.length == 0) {
            return "JPROBE - usage -";
        }
        String[] rest = new String[args.length - 1];
        System.arraycopy(args, 1, rest, 0, rest.length);
        try {
            String extra = run(verb, rest);
            return "JPROBE " + verb + " ok -" + (extra.isEmpty() ? "" : " " + extra);
        } catch (Answer a) {
            if (a.word.equals("usage")) {
                return "JPROBE " + verb + " usage -";
            }
            return "JPROBE " + verb + " error " + a.word;
        } catch (Throwable t) {
            String status = t instanceof AccessDeniedException ? "refused" : "error";
            String extra = "";
            if (verb.equals("exec") && t instanceof IOException) {
                String code = windowsError(t.getMessage());
                if (code != null) {
                    extra = " win=" + code;
                    if (code.equals("5") || code.equals("367")) {
                        status = "refused";
                    }
                }
            }
            return "JPROBE " + verb + " " + status + " " + t.getClass().getName() + extra;
        }
    }

    /** The digits after "error=" in a message, or null. Only the number is kept. */
    private static String windowsError(String message) {
        if (message == null) {
            return null;
        }
        Matcher m = WINDOWS_ERROR.matcher(message);
        return m.find() ? m.group(1) : null;
    }

    /** A value written so that it stays one word. */
    private static String word(String value) {
        return value == null ? "-" : value.replace("%", "%25").replace(" ", "%20");
    }

    private static void arguments(String[] a, int n) throws Answer {
        if (a.length != n) {
            throw new Answer("usage");
        }
    }

    private static String run(String verb, String[] a) throws Exception {
        switch (verb) {
            case "hello":
                arguments(a, 0);
                return "java=" + word(System.getProperty("java.version")) + " tmp="
                    + word(System.getProperty("java.io.tmpdir")) + " home=" + word(System.getProperty("user.home"))
                    + " dir=" + word(System.getProperty("user.dir"));
            case "read":
                arguments(a, 1);
                return read(Paths.get(a[0]));
            case "write":
                arguments(a, 1);
                byte[] made = "a made-up line of the Java probe\n".getBytes(StandardCharsets.US_ASCII);
                Files.write(Paths.get(a[0]), made);
                return "n=" + made.length;
            case "canon":
                arguments(a, 1);
                if (!new File(a[0]).getCanonicalPath().equals(a[0])) {
                    throw new Answer("mismatch");
                }
                return "";
            case "connect":
                arguments(a, 2);
                try (Socket s = new Socket()) {
                    s.connect(new InetSocketAddress(a[0], Integer.parseInt(a[1])), 5000);
                }
                return "";
            case "resolve":
                arguments(a, 1);
                return "n=" + InetAddress.getAllByName(a[0]).length;
            case "exec":
                if (a.length == 0) {
                    throw new Answer("usage");
                }
                return exec(a);
            case "image":
                arguments(a, 0);
                return image();
            case "threads":
                arguments(a, 1);
                return threads(Integer.parseInt(a[0]));
            case "gc":
                arguments(a, 0);
                return gc();
            default:
                throw new Answer("usage");
        }
    }

    private static String read(Path p) throws IOException {
        if (Files.isDirectory(p)) {
            int entries = 0;
            try (DirectoryStream<Path> listing = Files.newDirectoryStream(p)) {
                for (Path ignored : listing) {
                    entries++;
                }
            }
            return "n=" + entries + " what=dir";
        }
        return "n=" + Files.readAllBytes(p).length + " what=file";
    }

    private static String exec(String[] command) throws IOException, InterruptedException {
        Process child = new ProcessBuilder(command).redirectErrorStream(true).start();
        child.getOutputStream().close();
        // The child's output is read and dropped, so that a full pipe cannot hold it.
        byte[] sink = new byte[4096];
        while (child.getInputStream().read(sink) >= 0) {
            continue;
        }
        return "n=" + child.waitFor();
    }

    /** The picture written as FORMAT and read back; the same size must come back. */
    private static BufferedImage throughFormat(BufferedImage picture, String format) throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        if (!ImageIO.write(picture, format, bytes)) {
            throw new Answer("no_" + format + "_writer");
        }
        BufferedImage back = ImageIO.read(new ByteArrayInputStream(bytes.toByteArray()));
        if (back == null || back.getWidth() != picture.getWidth() || back.getHeight() != picture.getHeight()) {
            throw new Answer("no_" + format + "_reader");
        }
        return back;
    }

    private static String image() throws Exception {
        BufferedImage gradient = new BufferedImage(64, 48, BufferedImage.TYPE_INT_RGB);
        for (int y = 0; y < gradient.getHeight(); y++) {
            for (int x = 0; x < gradient.getWidth(); x++) {
                gradient.setRGB(x, y, (x * 4) << 16 | (y * 5) << 8 | 0x80);
            }
        }
        BufferedImage png = throughFormat(gradient, "png");
        BufferedImage jpeg = throughFormat(gradient, "jpeg");

        BufferedImage text = new BufferedImage(320, 60, BufferedImage.TYPE_INT_ARGB);
        Graphics2D pen = text.createGraphics();
        pen.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
        pen.setColor(Color.WHITE);
        pen.setFont(new Font(Font.SANS_SERIF, Font.PLAIN, 28));
        pen.drawString("menu probe 0123", 8, 40);
        pen.dispose();
        int ink = 0;
        for (int y = 0; y < text.getHeight(); y++) {
            for (int x = 0; x < text.getWidth(); x++) {
                if ((text.getRGB(x, y) >>> 24) != 0) {
                    ink++;
                }
            }
        }
        if (ink == 0) {
            throw new Answer("noink");
        }

        BufferedImage result = new BufferedImage(320, 120, BufferedImage.TYPE_INT_RGB);
        Graphics2D g = result.createGraphics();
        g.setColor(new Color(0x18, 0x20, 0x38));
        g.fillRect(0, 0, result.getWidth(), result.getHeight());
        g.drawImage(png, 8, 8, null);
        g.drawImage(jpeg, 80, 8, null);
        g.drawImage(text, 0, 60, null);
        g.dispose();
        File file = new File("image.png").getAbsoluteFile();
        if (!ImageIO.write(result, "png", file)) {
            throw new Answer("no_png_writer");
        }
        return "n=" + file.length() + " w=" + result.getWidth() + " h=" + result.getHeight() + " ink=" + ink;
    }

    private static String threads(int count) throws InterruptedException {
        final AtomicInteger finished = new AtomicInteger();
        List<Thread> started = new ArrayList<Thread>();
        for (int i = 0; i < count; i++) {
            final long seed = i;
            Thread t = new Thread(new Runnable() {
                @Override
                public void run() {
                    long x = seed;
                    for (int k = 0; k < 2000000; k++) {
                        x = x * 6364136223846793005L + 1442695040888963407L;
                    }
                    SINK.addAndGet(x);
                    finished.incrementAndGet();
                }
            }, "menu-jprobe-" + i);
            started.add(t);
            t.start();
        }
        for (Thread t : started) {
            t.join();
        }
        return "n=" + finished.get();
    }

    private static String gc() {
        ArrayDeque<byte[]> held = new ArrayDeque<byte[]>();
        int made = 0;
        for (int i = 0; i < 200; i++) {
            byte[] block = new byte[1 << 20];
            for (int k = 0; k < block.length; k += 4096) {
                block[k] = (byte) i;
            }
            held.addLast(block);
            if (held.size() > 64) {
                held.removeFirst();
            }
            made++;
        }
        held.clear();
        System.gc();
        Runtime rt = Runtime.getRuntime();
        long usedMb = (rt.totalMemory() - rt.freeMemory()) >> 20;
        return "n=" + made + " heap_mb=" + (rt.maxMemory() >> 20) + " used_mb=" + usedMb;
    }
}
