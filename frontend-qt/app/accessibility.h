#pragma once

#include <QObject>

#include <functional>

bool systemPrefersReducedMotion();
void observeSystemReducedMotion(QObject *context, std::function<void(bool)> callback);
