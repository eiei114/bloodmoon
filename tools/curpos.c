#include <ApplicationServices/ApplicationServices.h>
#include <stdio.h>
// Prints the pointer position, the main display size in points, and whether Shift is held.
int main(void) {
    CGEventRef e = CGEventCreate(NULL);
    CGPoint p = CGEventGetLocation(e);
    CFRelease(e);
    CGRect b = CGDisplayBounds(CGMainDisplayID());
    printf("%.1f %.1f %.0f %.0f %d\n", p.x, p.y, b.size.width, b.size.height,
           (int)CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState, 0x38));
    return 0;
}
