package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.LongAdder;

/**
 * Zero-contention live telemetry counters displayed on the in-game F3 Debug Screen and Console.
 *
 * Ultra-hot per-sample noise & biome ops batch into a thread-local array and flush to {@link LongAdder}
 * only once every 256 calls, eliminating multi-core atomic cache-line traffic.
 */
public final class OxideMetrics {
    private static final int BATCH_MASK = 255;
    private static final int IDX_PERLIN = 0;
    private static final int IDX_NORMAL = 1;
    private static final int IDX_BLENDED = 2;
    private static final int IDX_SIMPLEX = 3;
    private static final int IDX_VORONOI = 4;

    private static final ThreadLocal<int[]> LOCAL_COUNTS = ThreadLocal.withInitial(() -> new int[5]);

    private static final LongAdder BITSTORAGE_UNPACKS = new LongAdder();
    private static final LongAdder SECTION_SCANS = new LongAdder();
    private static final LongAdder SECTIONS_SKIPPED = new LongAdder();
    private static final LongAdder HEIGHTMAPS_PRIMED = new LongAdder();
    private static final LongAdder LIGHT_OPS = new LongAdder();
    private static final LongAdder LIGHT_COMPACTED = new LongAdder();
    private static final LongAdder PERLIN_SAMPLES = new LongAdder();
    private static final LongAdder NORMAL_NOISE_SAMPLES = new LongAdder();
    private static final LongAdder BLENDED_NOISE_SAMPLES = new LongAdder();
    private static final LongAdder SIMPLEX_NOISE_SAMPLES = new LongAdder();
    private static final LongAdder VORONOI_BIOMES = new LongAdder();
    private static final LongAdder PARTICLES_CULLED = new LongAdder();
    private static final LongAdder ENTITIES_CULLED = new LongAdder();
    private static final LongAdder BLOCK_ENTITIES_CULLED = new LongAdder();
    private static final AtomicInteger THREADS_TUNED = new AtomicInteger();
    private static volatile boolean dfuSkipped;
    private static long lastHudFrameNs;

    private OxideMetrics() {}

    public static void markDfuSkipped() {
        dfuSkipped = true;
    }

    public static void incBitStorage() {
        BITSTORAGE_UNPACKS.increment();
    }

    public static void incSectionScan() {
        SECTION_SCANS.increment();
    }

    public static void incSectionSkipped() {
        SECTIONS_SKIPPED.increment();
    }

    public static void incHeightmapPrimed() {
        HEIGHTMAPS_PRIMED.increment();
    }

    public static void incLightOp() {
        LIGHT_OPS.increment();
    }

    public static void incLightCompacted() {
        LIGHT_COMPACTED.increment();
    }

    /**
     * Render-thread deduplication gate so F3 HUD lines render exactly once per frame even when
     * both `DebugEntryFps` and `DebugEntryMemory` mixins are active on Minecraft 26.x.
     */
    public static boolean claimHudFrame() {
        long now = System.nanoTime();
        if ((now - lastHudFrameNs) < 4_000_000L) {
            return false;
        }
        lastHudFrameNs = now;
        return true;
    }

    public static void incPerlin() {
        int[] c = LOCAL_COUNTS.get();
        if ((++c[IDX_PERLIN] & BATCH_MASK) == 0) {
            PERLIN_SAMPLES.add(256L);
            c[IDX_PERLIN] = 0;
        }
    }

    public static void incNormalNoise() {
        int[] c = LOCAL_COUNTS.get();
        if ((++c[IDX_NORMAL] & BATCH_MASK) == 0) {
            NORMAL_NOISE_SAMPLES.add(256L);
            c[IDX_NORMAL] = 0;
        }
    }

    public static void addNormalNoise(int n) {
        if (n > 0) {
            NORMAL_NOISE_SAMPLES.add(n);
        }
    }

    public static void incBlendedNoise() {
        int[] c = LOCAL_COUNTS.get();
        if ((++c[IDX_BLENDED] & BATCH_MASK) == 0) {
            BLENDED_NOISE_SAMPLES.add(256L);
            c[IDX_BLENDED] = 0;
        }
    }

    public static void addBlendedNoise(int n) {
        if (n > 0) {
            BLENDED_NOISE_SAMPLES.add(n);
        }
    }

    public static void incSimplexNoise() {
        int[] c = LOCAL_COUNTS.get();
        if ((++c[IDX_SIMPLEX] & BATCH_MASK) == 0) {
            SIMPLEX_NOISE_SAMPLES.add(256L);
            c[IDX_SIMPLEX] = 0;
        }
    }

    public static void incVoronoiBiome() {
        int[] c = LOCAL_COUNTS.get();
        if ((++c[IDX_VORONOI] & BATCH_MASK) == 0) {
            VORONOI_BIOMES.add(256L);
            c[IDX_VORONOI] = 0;
        }
    }

    public static void incParticleCulled() {
        PARTICLES_CULLED.increment();
    }

    public static void incEntityCulled() {
        ENTITIES_CULLED.increment();
    }

    public static void incBlockEntityCulled() {
        BLOCK_ENTITIES_CULLED.increment();
    }

    public static void setThreadsTuned(int count) {
        THREADS_TUNED.set(count);
    }

    public static String formatCompact(long value) {
        if (value >= 1_000_000L) {
            return String.format(Locale.ROOT, "%.1fM", value / 1_000_000.0);
        }
        if (value >= 1_000L) {
            return String.format(Locale.ROOT, "%.1fk", value / 1_000.0);
        }
        return Long.toString(value);
    }

    public static String hudHeader() {
        boolean rustLive = OxideCompanionMod.bridge() != null;
        String status = rustLive
            ? "Rust ABI v" + OxideNativeBridge.EXPECTED_ABI_VERSION
            : "Passive";
        String dfu = dfuSkipped ? " • LazyDFU" : "";
        String lowCore = Runtime.getRuntime().availableProcessors() <= 4 ? " • Low-Core" : "";
        return "\u00a7aOxideEngine v0.15.0-beta.1 \u00a77(" + status + " • " + OxideMixinPlugin.enabledCount() + " Mixins" + dfu + lowCore + ")";
    }

    public static String hudDetails() {
        long chunks = BITSTORAGE_UNPACKS.sum() + SECTION_SCANS.sum();
        long hmaps = HEIGHTMAPS_PRIMED.sum();
        long light = LIGHT_OPS.sum();
        long lightComp = LIGHT_COMPACTED.sum();
        long noise = PERLIN_SAMPLES.sum() + NORMAL_NOISE_SAMPLES.sum()
            + BLENDED_NOISE_SAMPLES.sum() + SIMPLEX_NOISE_SAMPLES.sum();
        long biomes = VORONOI_BIOMES.sum();
        long particles = PARTICLES_CULLED.sum();
        long culled = ENTITIES_CULLED.sum() + BLOCK_ENTITIES_CULLED.sum();
        int threads = THREADS_TUNED.get();

        StringBuilder sb = new StringBuilder(160);
        sb.append("\u00a7bRust Ops: \u00a7fChunks ").append(formatCompact(chunks));
        if (hmaps > 0L) {
            sb.append(" • HMap ").append(formatCompact(hmaps));
        }
        if (light > 0L) {
            sb.append(" • Light ").append(formatCompact(light));
            if (lightComp > 0L) {
                sb.append("(-").append(formatCompact(lightComp)).append(")");
            }
        }
        if (noise > 0L) {
            sb.append(" • Noise ").append(formatCompact(noise));
        }
        if (biomes > 0L) {
            sb.append(" • Biomes ").append(formatCompact(biomes));
        }
        sb.append(" • Particles -").append(formatCompact(particles));
        if (culled > 0L) {
            sb.append(" • Occluded -").append(formatCompact(culled));
        }
        if (threads > 0) {
            sb.append(" • Threads ").append(threads);
        }
        return sb.toString();
    }

    public static String plainSummary() {
        long totalNoise = PERLIN_SAMPLES.sum() + NORMAL_NOISE_SAMPLES.sum()
            + BLENDED_NOISE_SAMPLES.sum() + SIMPLEX_NOISE_SAMPLES.sum();
        return String.format(
            Locale.ROOT,
            "Chunks=%s (Scans=%s, Skipped=%s, HMaps=%s, Light=%s, LightCompacted=%s), Noise=%s (Perlin=%s, Normal=%s, Blended40=%s, Simplex=%s), Biomes=%s, ParticlesCulled=%s, Occluded=%s, ThreadsTuned=%d, LazyDFU=%s",
            formatCompact(BITSTORAGE_UNPACKS.sum()),
            formatCompact(SECTION_SCANS.sum()),
            formatCompact(SECTIONS_SKIPPED.sum()),
            formatCompact(HEIGHTMAPS_PRIMED.sum()),
            formatCompact(LIGHT_OPS.sum()),
            formatCompact(LIGHT_COMPACTED.sum()),
            formatCompact(totalNoise),
            formatCompact(PERLIN_SAMPLES.sum()),
            formatCompact(NORMAL_NOISE_SAMPLES.sum()),
            formatCompact(BLENDED_NOISE_SAMPLES.sum()),
            formatCompact(SIMPLEX_NOISE_SAMPLES.sum()),
            formatCompact(VORONOI_BIOMES.sum()),
            formatCompact(PARTICLES_CULLED.sum()),
            formatCompact(ENTITIES_CULLED.sum() + BLOCK_ENTITIES_CULLED.sum()),
            THREADS_TUNED.get(),
            dfuSkipped
        );
    }
}
