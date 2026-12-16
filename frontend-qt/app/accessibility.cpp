#include "accessibility.h"

bool systemPrefersReducedMotion() {
    return false;
}

void observeSystemReducedMotion(QObject *, std::function<void(bool)>) {
}
