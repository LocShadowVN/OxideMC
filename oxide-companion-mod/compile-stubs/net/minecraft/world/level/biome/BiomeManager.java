package net.minecraft.world.level.biome;

import net.minecraft.core.Holder;

public class BiomeManager {
    public interface NoiseBiomeSource {
        Holder<Biome> getNoiseBiome(int x, int y, int z);
    }
}
