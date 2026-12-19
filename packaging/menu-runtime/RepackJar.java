// Repacks one Java archive so that its bytes depend on its entries and on one date alone.
//
// libbluray's own build makes its two Java archives with Ant, which writes the time of the build into every entry
// and takes the entries in whatever order the folder gives them. The build file cannot be changed, so the build
// runs this program over each archive afterwards; two builds of the same sources then give the same archive.
//
// Run as a source file, with a Java of version 11 or later:
//   java packaging/menu-runtime/RepackJar.java <in.jar> <out.jar> <epoch seconds>
//
// What it writes to <out.jar>:
//  - the entries in a fixed order: META-INF/ if the input has it, META-INF/MANIFEST.MF, then every other name
//    sorted as Java compares strings (for the names accepted here, that is plain byte order);
//  - every entry stored, not compressed, with its size, compressed size and CRC-32 (cyclic redundancy check) set
//    before it is written; a folder's entry has size 0;
//  - the same time on every entry: the given number of seconds since 1970-01-01T00:00:00Z, read as a date and time
//    in UTC (Coordinated Universal Time) and not in the machine's time zone;
//  - no extra field and no comment on any entry, and no comment on the archive.
// Each entry is made anew from its name and bytes; nothing of the input's entry header is copied.
//
// The date must be a whole number of seconds from 1980-01-01T00:00:00Z to 2107-12-31T23:59:58Z. Outside that
// range an archive's time cannot be written in its ordinary field, and Java then adds an extra field whose
// contents depend on the machine's time zone, which would make the bytes differ between machines. A zip file
// keeps its times to a resolution of two seconds, so a date with an odd number of seconds is written as the even
// second just below it.
//
// After writing, the program reads the new archive back and requires the same names and, for each name, the same
// bytes as the input. The archive is first written to a temporary file beside <out.jar> and moved into place only
// after that check has passed, so a refusal never leaves an <out.jar>. An <out.jar> that exists already is refused
// before anything is read and is left as it was.
//
// On success it prints "repacked <n> entries" (every entry written, folders included) and exits 0. It refuses, with
// one line on standard error that starts "RepackJar: " and exit status 1, when: the number of arguments is not three;
// the date is not valid; <in.jar> cannot be read as an archive or holds no entries; it has no META-INF/MANIFEST.MF;
// a name is there twice; a name is empty or holds a character outside 0x20 to 0x7e; a folder's entry (a name that
// ends with /) holds bytes; <out.jar> exists; <out.jar> cannot be written; or the read-back check fails. A failure to
// read names <in.jar>, and a failure to write or to read back names <out.jar>.
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Enumeration;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;

public class RepackJar {
    private static final String MANIFEST = "META-INF/MANIFEST.MF";
    private static final String META_DIR = "META-INF/";

    /** A reason to refuse; its message is the one line printed. */
    private static final class Refusal extends Exception {
        private static final long serialVersionUID = 1L;

        Refusal(String message) {
            super(message);
        }
    }

    public static void main(String[] args) {
        try {
            run(args);
        } catch (Refusal e) {
            fail(e.getMessage());
        } catch (IOException e) {
            fail("cannot read or write an archive: " + e);
        } catch (RuntimeException e) {
            // A malformed archive can make the standard library throw an unchecked exception; it is still a refusal.
            fail("cannot process the archive: " + e);
        }
    }

    private static void fail(String message) {
        // Keep the answer to one line whatever the message holds.
        System.err.println("RepackJar: " + message.replace('\r', ' ').replace('\n', ' '));
        System.exit(1);
    }

    private static void run(String[] args) throws Refusal, IOException {
        if (args.length != 3) {
            throw new Refusal("expected three arguments (<in.jar> <out.jar> <epoch seconds>), found " + args.length);
        }
        Path in = Paths.get(args[0]);
        Path out = Paths.get(args[1]);
        LocalDateTime time = parseDate(args[2]);

        if (Files.exists(out, LinkOption.NOFOLLOW_LINKS)) {
            throw new Refusal("the output file " + out + " exists already");
        }
        if (!Files.isRegularFile(in)) {
            throw new Refusal("the input " + in + " is not a file");
        }

        Map<String, byte[]> entries;
        try {
            entries = readEntries(in);
        } catch (IOException e) {
            throw new Refusal("cannot read the input " + in + ": " + e);
        }
        if (entries.isEmpty()) {
            throw new Refusal("the input " + in + " is not an archive or holds no entries");
        }
        if (!entries.containsKey(MANIFEST)) {
            throw new Refusal("the input " + in + " has no " + MANIFEST);
        }

        List<String> order = new ArrayList<String>();
        if (entries.containsKey(META_DIR)) {
            order.add(META_DIR);
        }
        order.add(MANIFEST);
        for (String name : entries.keySet()) { // sorted by String.compareTo
            if (!name.equals(META_DIR) && !name.equals(MANIFEST)) {
                order.add(name);
            }
        }

        Path parent = out.toAbsolutePath().getParent();
        Path temp;
        try {
            temp = Files.createTempFile(parent, ".repack-", ".tmp");
        } catch (IOException e) {
            throw new Refusal("cannot write the output " + out + ": " + e);
        }
        try {
            write(temp, order, entries, time);
            verify(temp, entries);
            Files.move(temp, out);
        } catch (IOException e) {
            throw new Refusal("cannot write the output " + out + ": " + e);
        } finally {
            Files.deleteIfExists(temp);
        }
        System.out.println("repacked " + order.size() + " entries");
    }

    private static LocalDateTime parseDate(String text) throws Refusal {
        long min = LocalDateTime.of(1980, 1, 1, 0, 0, 0).toEpochSecond(ZoneOffset.UTC);
        long max = LocalDateTime.of(2107, 12, 31, 23, 59, 58).toEpochSecond(ZoneOffset.UTC);
        long epoch;
        try {
            epoch = Long.parseLong(text);
        } catch (NumberFormatException e) {
            throw new Refusal("the date '" + text + "' is not a whole number of seconds");
        }
        if (epoch < min || epoch > max) {
            throw new Refusal("the date " + epoch + " is outside " + min + " to " + max
                    + " (1980-01-01T00:00:00Z to 2107-12-31T23:59:58Z)");
        }
        return LocalDateTime.ofEpochSecond(epoch, 0, ZoneOffset.UTC);
    }

    /** Reads every entry of the archive into memory, by name, in String.compareTo order. */
    private static Map<String, byte[]> readEntries(Path in) throws Refusal, IOException {
        Map<String, byte[]> entries = new TreeMap<String, byte[]>();
        try (ZipInputStream zin = new ZipInputStream(Files.newInputStream(in))) {
            ZipEntry entry;
            while ((entry = zin.getNextEntry()) != null) {
                String name = entry.getName();
                checkName(name, in);
                if (entries.containsKey(name)) {
                    throw new Refusal("the input " + in + " has the name " + name + " twice");
                }
                byte[] bytes = readAll(zin);
                if (name.endsWith("/") && bytes.length > 0) {
                    throw new Refusal("the input " + in + " has the folder entry " + name + ", which holds "
                            + bytes.length + " bytes");
                }
                entries.put(name, bytes);
            }
        }
        return entries;
    }

    private static void checkName(String name, Path in) throws Refusal {
        if (name.isEmpty()) {
            throw new Refusal("the input " + in + " has an entry with an empty name");
        }
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            if (c < 0x20 || c > 0x7e) {
                StringBuilder shown = new StringBuilder();
                for (int j = 0; j < name.length(); j++) {
                    char d = name.charAt(j);
                    if (d < 0x20 || d > 0x7e) {
                        shown.append(String.format("\\u%04x", (int) d));
                    } else {
                        shown.append(d);
                    }
                }
                throw new Refusal("the input " + in + " has the name " + shown + ", which holds the character \\u"
                        + String.format("%04x", (int) c) + " outside 0x20 to 0x7e");
            }
        }
    }

    private static byte[] readAll(InputStream stream) throws IOException {
        ByteArrayOutputStream buffer = new ByteArrayOutputStream();
        byte[] chunk = new byte[8192];
        int n;
        while ((n = stream.read(chunk)) > 0) {
            buffer.write(chunk, 0, n);
        }
        return buffer.toByteArray();
    }

    private static void write(Path file, List<String> order, Map<String, byte[]> entries, LocalDateTime time)
            throws IOException {
        // ZipOutputStream and not JarOutputStream: the latter adds an extra field of its own to the first entry.
        try (ZipOutputStream zout = new ZipOutputStream(Files.newOutputStream(file))) {
            for (String name : order) {
                byte[] bytes = entries.get(name);
                CRC32 crc = new CRC32();
                crc.update(bytes, 0, bytes.length);
                ZipEntry entry = new ZipEntry(name);
                entry.setMethod(ZipEntry.STORED);
                entry.setSize(bytes.length);
                entry.setCompressedSize(bytes.length);
                entry.setCrc(crc.getValue());
                entry.setTimeLocal(time);
                zout.putNextEntry(entry);
                zout.write(bytes, 0, bytes.length);
                zout.closeEntry();
            }
        }
    }

    /** Requires that the written archive has the input's names, no more and no fewer, with the input's bytes. */
    private static void verify(Path written, Map<String, byte[]> entries) throws Refusal, IOException {
        Set<String> seen = new HashSet<String>();
        try (ZipFile zip = new ZipFile(written.toFile())) {
            Enumeration<? extends ZipEntry> all = zip.entries();
            while (all.hasMoreElements()) {
                ZipEntry entry = all.nextElement();
                String name = entry.getName();
                byte[] want = entries.get(name);
                if (want == null) {
                    throw new Refusal("the written archive has the name " + name + ", which the input does not");
                }
                if (!seen.add(name)) {
                    throw new Refusal("the written archive has the name " + name + " twice");
                }
                byte[] got = name.endsWith("/") ? new byte[0] : readAll(zip.getInputStream(entry));
                if (!Arrays.equals(want, got)) {
                    throw new Refusal("the written archive holds other bytes for " + name + " than the input");
                }
            }
        }
        if (seen.size() != entries.size()) {
            throw new Refusal("the written archive has " + seen.size() + " names but the input has " + entries.size());
        }
    }
}
