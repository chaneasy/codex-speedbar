typedef struct { double x, dx, dy, alpha; } IconStroke;
void setIconBars(const IconStroke *frame);
void showValues(char **fields, int count, int warn, const char *description);
void drawFixture(int chinese, double fraction, int dark, int up);
typedef struct { char display[64]; double right, top; } BarPosition;
void restorePosition(const char *display, double right, double top);
int takePosition(BarPosition *result);
