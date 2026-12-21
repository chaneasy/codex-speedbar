// The fixed-height header keeps the speed in place as samples arrive.
#include <string.h>
enum { compact = 82, trendLimit = 51, plotLeft = 154, plotRight = 205,
       plotTop = 14, plotHeight = 17, plotBottom = 37 };
static TrendPoint trend[trendLimit];
static int trendCount, trendActive;
static double trendPulse;
static void invalidateTrend(void);

void setTrend(const TrendPoint *points, int n, int active, double pulse) {
    if (n < 0 || n > trendLimit) return;
    size_t bytes = sizeof(*points) * n;
    if (trendCount == n && trendActive == active && trendPulse == pulse &&
        !memcmp(trend, points, bytes)) return;
    memcpy(trend, points, bytes);
    trendCount = n;
    trendActive = active;
    trendPulse = pulse;
    invalidateTrend();
}
