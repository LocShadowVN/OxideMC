package dev.oxidemc.companion.mixin;

import dev.oxidemc.companion.OxideWorldOcclusion;
import net.minecraft.client.renderer.culling.Frustum;
import net.minecraft.client.renderer.feature.ModelFeatureRenderer;
import net.minecraft.world.level.block.entity.BlockEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Rust 3D DDA occlusion culling for BlockEntities on MC 26.x builds with the 5-argument
 * `tryExtractRenderState(..., boolean isGloballyRendered, Frustum frustum)` overload.
 */
@Mixin(targets = "net.minecraft.client.renderer.blockentity.BlockEntityRenderDispatcher", priority = 1200, remap = false)
public abstract class RustBlockEntityOcclusionV3Mixin {
    @Inject(
        method = "tryExtractRenderState(Lnet/minecraft/world/level/block/entity/BlockEntity;FLnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;ZLnet/minecraft/client/renderer/culling/Frustum;)Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;",
        at = @At("HEAD"),
        cancellable = true,
        require = 0
    )
    private void oxide$cullOccludedBlockEntityV3(
        BlockEntity blockEntity,
        float partialTick,
        ModelFeatureRenderer.CrumblingOverlay crumblingOverlay,
        boolean isGloballyRendered,
        Frustum frustum,
        CallbackInfoReturnable<Object> cir
    ) {
        if (!isGloballyRendered && OxideWorldOcclusion.isBlockEntityOccluded(blockEntity)) {
            cir.setReturnValue(null);
        }
    }
}
