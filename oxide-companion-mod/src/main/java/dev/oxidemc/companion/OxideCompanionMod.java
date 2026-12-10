package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.bridge.OxideNativeBridge;
import net.fabricmc.api.ClientModInitializer;

/**
 * Client entrypoint and lazy Rust FFM initializer for the Oxide Native FFM + Mixin Acceleration Mod.
 *
 * Stacks cleanly alongside Sodium, Lithium, ImmediatelyFast, FerriteCore, and Quilt/Fabric mods:
 * - Java 22+ Project Panama FFM ABI v7 (`liboxidemc_native.so` / `.dll` / `.dylib`)
 * - C2 constant-folded `static final MethodHandle` dispatch (`OxideFastHandles`)
 * - Self-verifying Mixin hooks (LazyDFU fast boot, zero-copy Rust SimpleBitStorage unpacking,
 *   direct BitStorage chunk-section block counting & occlusion scanning, SIMD DataLayer lighting,
 *   fused 40-octave BlendedNoise, dual-Perlin NormalNoise, PerlinSimplexNoise, 2D/3D SimplexNoise,
 *   Voronoi Biome zoom, lock-free Rust 3D DDA culling, and dual-entry F3 HUD telemetry).
 */
public final class OxideCompanionMod implements ClientModInitializer {
    public static final int EXPECTED_ABI = OxideNativeBridge.EXPECTED_ABI_VERSION;
    private static volatile OxideNativeRuntime runtime;
    private static volatile boolean fastHandlesReady;
    private static volatile boolean initAttempted;

    @Override
    public void onInitializeClient() {
        long t0 = System.nanoTime();
        ensureInitialized();
        OxideThreadGovernor.start();
        if (runtime != null && OxideMixinPlugin.needsWorldOcclusionScanner()) {
            OxideWorldOcclusion.startBackgroundScanner();
        }
        double initMs = (System.nanoTime() - t0) / 1_000_000.0;
        System.out.printf(
            java.util.Locale.ROOT,
            "[OxideCompanion] Client init complete in %.1f ms | Active Mixins: %s%n",
            initMs,
            OxideMixinPlugin.summary()
        );
    }

    public static void ensureInitialized() {
        if (initAttempted) {
            return;
        }
        synchronized (OxideCompanionMod.class) {
            if (initAttempted) {
                return;
            }
            try {
                OxideNativeBridge candidate = OxideNativeBridge.loadFromSystemProperty();
                if (candidate == null) {
                    System.out.println("[OxideCompanion] Native library property (-Doxidemc.native.lib) not set; Rust FFM kernels passive.");
                    return;
                }
                int abi = candidate.abiVersion();
                if (abi != EXPECTED_ABI) {
                    System.err.println("[OxideCompanion] ABI mismatch: expected v" + EXPECTED_ABI + ", got v" + abi + " (rebuild/update launcher).");
                    return;
                }
                OxideNativeRuntime rt = new OxideNativeRuntime(candidate);
                String report = rt.runStartupSelfTest();
                // Publish fastHandlesReady BEFORE runtime & initAttempted so worker threads never race into -1L fallback
                boolean fastOk = OxideFastHandles.READY;
                fastHandlesReady = fastOk;
                runtime = rt;
                System.out.println("[OxideCompanion] Connected to Rust liboxidemc_native — " + report + " (C2FastHandles=" + fastOk + ")");
            } catch (Throwable t) {
                System.err.println("[OxideCompanion] Native FFM bridge disabled: " + t.getMessage());
            } finally {
                initAttempted = true;
            }
        }
    }

    public static boolean isFastReady() {
        return fastHandlesReady;
    }

    public static OxideNativeRuntime runtime() {
        return runtime;
    }

    public static OxideNativeBridge bridge() {
        OxideNativeRuntime rt = runtime;
        return rt != null ? rt.bridge() : null;
    }

    public static OxideNativeBridge bridgeOrInit() {
        OxideNativeRuntime rt = runtime;
        if (rt != null) {
            return rt.bridge();
        }
        if (!initAttempted) {
            ensureInitialized();
            rt = runtime;
            return rt != null ? rt.bridge() : null;
        }
        return null;
    }
}
