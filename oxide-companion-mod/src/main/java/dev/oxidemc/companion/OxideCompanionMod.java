package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideFastHandles;
import dev.oxidemc.bridge.OxideNativeBridge;

/**
 * Client entrypoint and lazy Rust FFM initializer for the Oxide Native FFM + Mixin Acceleration Mod.
 *
 * Stacks cleanly alongside Sodium, Lithium, ImmediatelyFast, FerriteCore, and Quilt/Fabric mods:
 * - Java 22+ Project Panama FFM ABI v6 (`liboxidemc_native.so` / `.dll` / `.dylib`)
 * - C2 constant-folded `static final MethodHandle` dispatch (`OxideFastHandles`)
 * - Self-verifying Mixin hooks (LazyDFU fast boot, zero-copy Rust SimpleBitStorage unpacking,
 *   direct BitStorage occlusion scanner, fused 40-octave BlendedNoise, dual-Perlin NormalNoise,
 *   PerlinSimplexNoise, Voronoi Biome zoom, and lock-free Rust 3D DDA culling).
 */
public final class OxideCompanionMod {
    public static final int EXPECTED_ABI = OxideNativeBridge.EXPECTED_ABI_VERSION;
    private static volatile OxideNativeRuntime runtime;
    private static volatile boolean fastHandlesReady;
    private static volatile boolean initAttempted;

    public static void onInitializeClient() {
        ensureInitialized();
        OxideThreadGovernor.start();
        if (runtime != null && OxideMixinPlugin.needsWorldOcclusionScanner()) {
            OxideWorldOcclusion.startBackgroundScanner();
        }
        System.out.println("[OxideCompanion] Active Mixins: " + OxideMixinPlugin.summary());
    }

    public static void ensureInitialized() {
        if (initAttempted) {
            return;
        }
        synchronized (OxideCompanionMod.class) {
            if (initAttempted) {
                return;
            }
            initAttempted = true;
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
                runtime = rt;
                // Initialize static-final C2-inlinable MethodHandle table AFTER symbol lookup succeeds
                fastHandlesReady = OxideFastHandles.READY;
                System.out.println("[OxideCompanion] Connected to Rust liboxidemc_native — " + report + " (C2FastHandles=" + fastHandlesReady + ")");
            } catch (Throwable t) {
                System.err.println("[OxideCompanion] Native FFM bridge disabled: " + t.getMessage());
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
