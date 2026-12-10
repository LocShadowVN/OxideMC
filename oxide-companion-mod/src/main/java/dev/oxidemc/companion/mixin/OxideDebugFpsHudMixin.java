package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideMetrics;
import net.minecraft.client.gui.components.debug.DebugScreenDisplayer;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.chunk.LevelChunk;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Primary F3 HUD telemetry injection on `DebugEntryFps` (top-left of Minecraft 26.x F3 overlay).
 * Deduplicated per frame with {@link OxideDebugHudMixin} so OxideEngine always displays cleanly once.
 */
@Mixin(targets = "net.minecraft.client.gui.components.debug.DebugEntryFps", remap = false)
public abstract class OxideDebugFpsHudMixin {
    @Inject(
        method = "display(Lnet/minecraft/client/gui/components/debug/DebugScreenDisplayer;Lnet/minecraft/world/level/Level;Lnet/minecraft/world/level/chunk/LevelChunk;Lnet/minecraft/world/level/chunk/LevelChunk;)V",
        at = @At("TAIL"),
        require = 0
    )
    private void oxide$appendFpsHudLines(
        DebugScreenDisplayer displayer,
        Level level,
        LevelChunk clientChunk,
        LevelChunk serverChunk,
        CallbackInfo ci
    ) {
        if (displayer != null && OxideMetrics.claimHudFrame()) {
            displayer.addLine(OxideMetrics.hudHeader());
            displayer.addLine(OxideMetrics.hudDetails());
        }
    }
}
