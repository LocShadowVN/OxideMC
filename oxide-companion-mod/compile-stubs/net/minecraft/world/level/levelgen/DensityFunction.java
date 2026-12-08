package net.minecraft.world.level.levelgen;

public interface DensityFunction {
    interface FunctionContext {
        int blockX();
        int blockY();
        int blockZ();
    }
}
