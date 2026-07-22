#include "value.h"
#define EXTRA 4

int main(void) {
#ifdef INCLUDED_VALUE
    return INCLUDED_VALUE + EXTRA;
#else
    return 1;
#endif
}
