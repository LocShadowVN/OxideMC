package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.LongAdder;

/**
 * Lock-free live telemetry counters displayed on the in-game F3 Debug Screen and Console.
 */
public final class OxideMetrics {
    private static final LongAdder BITSTORAGE_UNPACKS = new LongAdder();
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

    private OxideMetrics() {}

    public static void markDfuSkipped() {
        dfuSkipped = true;
    }

    public static void incBitStorage() {
        BITSTORAGE_UNPACKS.increment();
    }

    public static void incPerlin() {
        PERLIN_SAMPLES.increment();
    }

    public static void incNormalNoise() {
        NORMAL_NOISE_SAMPLES.increment();
    }

    public static void incBlendedNoise() {
        BLENDED_NOISE_SAMPLES.increment();
    }

    public static void incSimplexNoise() {
        SIMPLEX_NOISE_SAMPLES.increment();
    }

    public static void incVoronoiBiome() {
        VORONOI_BIOMES.increment();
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
        return "\u00a7aOxideEngine v0.8.0 \u00a77(" + status + " • " + OxideMixinPlugin.enabledCount() + " Mixins" + dfu + ")";
    }

    public static String hudDetails() {
        long chunks = BITSTORAGE_UNPACKS.sum();
        long noise = PERLIN_SAMPLES.sum() + NORMAL_NOISE_SAMPLES.sum()
            + BLENDED_NOISE_SAMPLES.sum() + SIMPLEX_NOISE_SAMPLES.sum();
        long biomes = VORONOI_BIOMES.sum();
        long particles = PARTICLES_CULLED.sum();
        long culled = ENTITIES_CULLED.sum() + BLOCK_ENTITIES_CULLED.sum();
        int threads = THREADS_TUNED.get();

        StringBuilder sb = new StringBuilder(112);
        sb.append("\u00a7bRust Ops: \u00a7fChunks ").append(formatCompact(chunks));
        sb.append(" • Noise ").append(formatCompact(noise));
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
            "Chunks=%s, Noise=%s (Perlin=%s, Normal=%s, Blended40=%s, Simplex=%s), Biomes=%s, ParticlesCulled=%s, Occluded=%s, ThreadsTuned=%d, LazyDFU=%s",
            formatCompact(BITSTORAGE_UNPACKS.sum()),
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
