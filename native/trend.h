// Shared display state. Rust owns the sampling clock and normalizes both axes.
#include <string.h>
enum { trendHeight = 50, trendLimit = 49 };
static TrendPoint trend[trendLimit];
static int trendCount, trendActive, trendEstimated;
static double trendLow, trendHigh, trendPulse;
static void invalidateTrend(void);

void setTrend(const TrendPoint *points, int n, double low, double high,
              int estimated, int active, double pulse) {
    if (n < 0 || n > trendLimit) return;
    size_t bytes = sizeof(*points) * n;
    if (trendCount == n && trendActive == active && trendEstimated == estimated &&
        trendLow == low && trendHigh == high && trendPulse == pulse &&
        !memcmp(trend, points, bytes)) return;
    memcpy(trend, points, bytes);
    trendCount = n;
    trendLow = low;
    trendHigh = high;
    trendActive = active;
    trendEstimated = estimated;
    trendPulse = pulse;
    invalidateTrend();
}
