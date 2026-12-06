package dev.oxidemc.companion;

import dev.oxidemc.bridge.OxideNativeBridge;

/**
 * Lightweight client entrypoint for the Oxide Native FFM Companion Mod.
 *
 * Loaded cleanly alongside Sodium/Lithium/Fabric mods with zero Mixin conflicts.
 * Verifies ABI compatibility with `liboxidemc_native` passed by OxideMC Launcher via:
 *   --enable-native-access=ALL-UNNAMED
 *   -Doxidemc.native.lib=/usr/lib/oxidemc/liboxidemc_native.so
 */
public final class OxideCompanionMod {
    public static final int EXPECTED_ABI = 2;
    private static OxideNativeBridge bridge;

    public void onInitializeClient() {
        try {
            OxideNativeBridge candidate = OxideNativeBridge.loadFromSystemProperty();
            if (candidate == null) {
                System.out.println("[OxideCompanion] Running without native library (-Doxidemc.native.lib not set).");
                return;
            }
            int abi = candidate.abiVersion();
            if (abi != EXPECTED_ABI) {
                System.err.println("[OxideCompanion] ABI mismatch: expected " + EXPECTED_ABI + ", got " + abi);
                return;
            }
            bridge = candidate;
            System.out.println("[OxideCompanion] Connected to Rust liboxidemc_native (FFM ABI v" + abi + ")!");
        } catch (Throwable t) {
            System.err.println("[OxideCompanion] Native FFM bridge disabled: " + t.getMessage());
        }
    }

    public static OxideNativeBridge bridge() {
        return bridge;
    }
}
