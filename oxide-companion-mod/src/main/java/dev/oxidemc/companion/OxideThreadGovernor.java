package dev.oxidemc.companion;

import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Low-overhead OS/JVM Thread Priority Governor preventing background chunk-generation workers
 * (`Worker-Main-*`, `IO-Worker-*`, chunk builders) from starving the client `Render thread`
 * during fast Creative flying or world loading on 2-core / low-end CPUs.
 *
 * Uses lock-free `ThreadGroup.enumerate` (zero safepoint stack-trace pause).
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
        gov.setPriority(Thread.MIN_PRIORITY);
        gov.start();
    }

    private static void governorLoop() {
        boolean lowCoreCpu = Runtime.getRuntime().availableProcessors() <= 4;
        Thread[] buf = new Thread[128];
        int ticks = 0;

        try {
            Thread.sleep(1500L);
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
                        buf[i] = null; // Avoid retaining dead Thread references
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
                                    // SecurityManager or OS-restricted priority
                                }
                            }
                            tuned++;
                        }
                    }
                    OxideMetrics.setThreadsTuned(tuned);
                }

                // Emit one concise live telemetry report ~25s after startup so Console confirms Rust activity
                ticks++;
                if (ticks == 6) {
                    System.out.println("[OxideEngine] Live Rust telemetry: " + OxideMetrics.plainSummary());
                }

                Thread.sleep(4000L);
            } catch (InterruptedException e) {
                return;
            } catch (Throwable ignored) {
                // Stay completely passive on any unexpected error
            }
        }
    }

    private static int desiredPriority(String name, boolean lowCoreCpu) {
        if ("Render thread".equals(name)) {
            return Thread.MAX_PRIORITY;
        }
        if (name.startsWith("Worker-Main")
            || name.startsWith("IO-Worker")
            || name.startsWith("Download-")) {
            return Thread.MIN_PRIORITY;
        }
        if (name.startsWith("Chunk Render Task Executor")
            || name.startsWith("Chunk-Builder")
            || name.startsWith("Sodium-")) {
            return Thread.MIN_PRIORITY + 1;
        }
        if (lowCoreCpu && "Server thread".equals(name)) {
            return Thread.NORM_PRIORITY - 1;
        }
        return -1;
    }
}
