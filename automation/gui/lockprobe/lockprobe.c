/*
 * Screen-lock probe for the Mac GUI broker (AUT-02).
 *
 * Links only the OS CoreGraphics/CoreFoundation frameworks. It prints exactly
 * `locked=0` or `locked=1` on stdout.
 *
 * macOS behavior (verified on 27.2.1): the `CGSSessionScreenIsLocked` key is
 * present in `CGSessionCopyCurrentDictionary()` only while the screen is
 * locked, and absent while it is unlocked. The broker therefore treats an
 * absent key as unlocked, and a present, non-zero/true value as locked. If the
 * console session dictionary cannot be read at all (no GUI session), the probe
 * fails closed with `locked=1` so GUI automation does not proceed.
 */
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <stdio.h>

int main(void) {
    CFDictionaryRef d = CGSessionCopyCurrentDictionary();
    if (d == NULL) {
        printf("locked=1\n");
        return 0;
    }
    int locked = 0;
    CFTypeRef v = CFDictionaryGetValue(d, CFSTR("CGSSessionScreenIsLocked"));
    if (v != NULL) {
        if (CFGetTypeID(v) == CFBooleanGetTypeID()) {
            locked = CFBooleanGetValue((CFBooleanRef)v) ? 1 : 0;
        } else if (CFGetTypeID(v) == CFNumberGetTypeID()) {
            long x = 0;
            CFNumberGetValue((CFNumberRef)v, kCFNumberLongType, &x);
            locked = (x != 0) ? 1 : 0;
        } else {
            /* Present but of an unknown type: assume locked (fail closed). */
            locked = 1;
        }
    }
    printf("locked=%d\n", locked);
    CFRelease(d);
    return 0;
}
