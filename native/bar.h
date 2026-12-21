// Called on the UI thread, except wakeBar which can be called by a worker.
void setupBar(void);
int isChinese(void);
int reduceMotion(void);
void wakeBar(void);
void watchLog(const char *path);
int takeLogChange(void);
int tickBar(int direct, int moving, int pulse);
void presentBar(double fraction);
typedef struct { double x, dx, dy, alpha; } IconStroke;
void setIconBars(const IconStroke *frame);
typedef struct { double x, y; } TrendPoint;
void setTrend(const TrendPoint *points, int count, int active, double pulse);
// Mode, speed, cache hit rate, local chat ID and local chat name.
enum { valueCount = 5, sessionRowHeight = 16, sessionValueX = 34, sessionWidth = 232 };
void showValues(char **fields, int count, int warn, int live, const char *description);
void drawFixture(int chinese, double fraction, int dark, int up);
typedef struct { char display[64]; double right, top; } BarPosition;
void restorePosition(const char *display, double right, double top);
int takePosition(BarPosition *result);
