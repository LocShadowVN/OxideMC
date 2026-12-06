package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;

/**
 * Lightweight, version-independent client entrypoint for the Oxide Native FFM Companion Mod.
 *
 * Works cleanly across Minecraft 26.x+ (Java 25+) alongside Sodium, Lithium, Fabric, and Quilt
 * with zero Mixin version fragility. Loads `liboxidemc_native` passed by OxideMC Launcher via:
 *   --enable-native-access=ALL-UNNAMED
 *   -Doxidemc.native.lib=/usr/lib/oxidemc/liboxidemc_native.so
 */
public final class OxideCompanionMod {
    public static final int EXPECTED_ABI = OxideNativeBridge.EXPECTED_ABI_VERSION;
    private static volatile OxideNativeRuntime runtime;

    public static void onInitializeClient() {
        try {
            OxideNativeBridge candidate = OxideNativeBridge.loadFromSystemProperty();
            if (candidate == null) {
                System.out.println("[OxideCompanion] Native library property (-Doxidemc.native.lib) not set; running passively.");
                return;
            }
            int abi = candidate.abiVersion();
            if (abi != EXPECTED_ABI) {
                System.err.println("[OxideCompanion] ABI mismatch: expected v" + EXPECTED_ABI + ", got v" + abi);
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

    public static OxideNativeRuntime runtime() {
        return runtime;
    }

    public static OxideNativeBridge bridge() {
        OxideNativeRuntime rt = runtime;
        return rt != null ? rt.bridge() : null;
    }
}
