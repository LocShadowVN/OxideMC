package dev.oxidemc.companion;

import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Windows- & Linux-safe gentle thread priority governor.
 *
 * Waits until startup/resource-reload settles (10s) and never demotes `Worker-Main` or `IO-Worker`
 * to `MIN_PRIORITY`, preventing Win32 priority starvation during world load, texture stitching,
 * and Sodium chunk meshing while still gently favoring the client Render thread.
 */
public final class OxideThreadGovernor {
    private static final AtomicBoolean STARTED = new AtomicBoolean(false);

    private OxideThreadGovernor() {}

    public static void start() {
        if (!STARTED.compareAndSet(false, true)) {
            return;
        }
        Thread gov = new Thread(OxideThreadGovernor::governorLoop, "Oxide-Thread-Governor");
        gov.setDaemon(true);
        gov.setPriority(Thread.MIN_PRIORITY + 1);
        gov.start();
    }

    private static void governorLoop() {
        boolean lowCoreCpu = Runtime.getRuntime().availableProcessors() <= 4;
        Thread[] buf = new Thread[128];
        int ticks = 0;

        // Let Minecraft bootstrap, resource loading, and texture baking run at full unthrottled speed!
        try {
            Thread.sleep(10_000L);
        } catch (InterruptedException e) {
            return;
        }

        while (true) {
            try {
                ThreadGroup root = Thread.currentThread().getThreadGroup();
                while (root != null && root.getParent() != null) {
                    root = root.getParent();
                }
                if (root != null) {
                    int est = root.activeCount() + 32;
                    if (est > buf.length) {
                        buf = new Thread[est];
                    }
                    int count = root.enumerate(buf, true);
                    int tuned = 0;
                    for (int i = 0; i < count; i++) {
                        Thread t = buf[i];
                        buf[i] = null;
                        if (t == null || !t.isAlive()) {
                            continue;
                        }
                        String name = t.getName();
                        if (name == null) {
                            continue;
                        }
                        int target = desiredPriority(name, lowCoreCpu);
                        if (target > 0) {
                            if (t.getPriority() != target) {
                                try {
                                    t.setPriority(target);
                                } catch (Throwable ignored) {
                                    // OS-restricted priority
                                }
                            }
                            tuned++;
                        }
                    }
                    OxideMetrics.setThreadsTuned(tuned);
                }

                ticks++;
                if (ticks == 4) {
                    System.out.println("[OxideEngine] Live Rust telemetry: " + OxideMetrics.plainSummary());
                }

                Thread.sleep(6000L);
            } catch (InterruptedException e) {
                return;
            } catch (Throwable ignored) {
                // Stay completely passive on any unexpected error
            }
        }
    }

    private static int desiredPriority(String name, boolean lowCoreCpu) {
        // Gentle +1 boost for Render thread (never MAX_PRIORITY, which starves Win32 GPU/IO/audio threads)
        if ("Render thread".equals(name)) {
            return Thread.NORM_PRIORITY + 1;
        }
        if ("Server thread".equals(name)) {
            return Thread.NORM_PRIORITY;
        }
        if (name.startsWith("Download-")) {
            return Thread.NORM_PRIORITY - 2;
        }
        // Only gently nudge background workers on <=4-thread CPUs; never drop to MIN_PRIORITY!
        if (lowCoreCpu) {
            if (name.startsWith("Worker-Main")
                || name.startsWith("Worker-Bootstrap")
                || name.startsWith("IO-Worker")
                || name.startsWith("Chunk Render Task Executor")
                || name.startsWith("Chunk-Builder")
                || name.startsWith("Sodium-")
                || name.startsWith("ForkJoinPool")
                || name.startsWith("c2me")) {
                return Thread.NORM_PRIORITY - 1;
            }
        }
        return -1;
    }
}
