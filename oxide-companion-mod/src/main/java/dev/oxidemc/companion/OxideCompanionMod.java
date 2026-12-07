package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;

/**
 * Client entrypoint and lazy Rust FFM initializer for the Oxide Native FFM + Mixin Acceleration Mod.
 *
 * Stacks cleanly alongside Sodium, Lithium, ImmediatelyFast, FerriteCore, and Quilt/Fabric mods:
 * - Java 25 Project Panama FFM ABI v3 (`liboxidemc_native.so` / `.dll` / `.dylib`)
 * - Self-verifying Mixin hooks (LazyDFU startup boost, zero-copy Rust SimpleBitStorage.unpack,
 *   bit-exact multi-octave Rust PerlinNoise, and Rust 3D DDA entity/block-entity/particle occlusion).
 */
public final class OxideCompanionMod {
    public static final int EXPECTED_ABI = OxideNativeBridge.EXPECTED_ABI_VERSION;
    private static volatile OxideNativeRuntime runtime;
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
                System.out.println("[OxideCompanion] Connected to Rust liboxidemc_native — " + report);
            } catch (Throwable t) {
                System.err.println("[OxideCompanion] Native FFM bridge disabled: " + t.getMessage());
            }
        }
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
