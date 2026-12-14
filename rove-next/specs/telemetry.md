# Audio-to-analysis telemetry

The trusted audio processor Tap copies finite waveform samples into non-overlapping 256-frame stereo windows while accumulating sample peaks, mean-square, cross-power, invalid-frame and clipped-frame counts. It does not change audio samples. Queue capacity is fixed at creation (1–64 windows); a full queue drops the newest window and increments a cumulative drop count. Sequence numbers expose discontinuities. The receiver can consume frames individually or discard intermediate frames with a bounded latest() operation.

At 48 kHz one window spans 5.333 ms. FFT, RMS conversion, rendering and other consumer work take place off the callback. A new queue is recommended for each audio session; endpoints must be reclaimed after processing has stopped. No live hardware backend, overlapping long FFT windows, UI update rate control or cross-app routing yet.

Tests cover transparency, partition invariance, exact meter readings, queue overflow, callback allocator activity and the waveform-to-FFT path.
