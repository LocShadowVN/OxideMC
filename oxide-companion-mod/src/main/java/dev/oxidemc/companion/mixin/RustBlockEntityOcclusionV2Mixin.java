package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideWorldOcclusion;
import net.minecraft.client.renderer.feature.ModelFeatureRenderer;
import net.minecraft.world.level.block.entity.BlockEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Rust 3D DDA occlusion culling for BlockEntities on MC 26.x builds with the 4-argument
 * `tryExtractRenderState(..., boolean isGloballyRendered)` overload.
 */
@Mixin(targets = "net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher", remap = false)
public abstract class RustBlockEntityOcclusionV2Mixin {
    @Inject(
        method = "tryExtractRenderState(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;Z)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$cullOccludedBlockEntityV2(
        BlockEntity blockEntity,
        float partialTick,
        ModelFeatureRenderer.CrumblingOverlay crumblingOverlay,
        boolean isGloballyRendered,
        CallbackInfoReturnable<Object> cir
    ) {
        if (!isGloballyRendered && OxideWorldOcclusion.isBlockEntityOccluded(blockEntity)) {
            cir.setReturnValue(null);
        }
    }
}
