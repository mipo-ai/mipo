#include "standaloneapp.h"

#include <QBuffer>
#include <QColor>
#include <QCryptographicHash>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFont>
#include <QFontMetricsF>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLinearGradient>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPointF>
#include <QProcess>
#include <QRadialGradient>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTransform>
#include <QtMath>

#include "standaloneapp_internal.h"

namespace {
using StandaloneAppInternal::makeError;

void skipSvgSeparators(const char *&ptr)
{
    while (*ptr == ' ' || *ptr == ',' || *ptr == '\t' || *ptr == '\n' || *ptr == '\r') {
        ++ptr;
    }
}

bool startsSvgNumber(const char *ptr)
{
    skipSvgSeparators(ptr);
    const char ch = *ptr;
    return (ch >= '0' && ch <= '9') || ch == '-' || ch == '+' || ch == '.';
}

bool readSvgNumber(const char *&ptr, qreal &out)
{
    skipSvgSeparators(ptr);
    const char *start = ptr;
    bool negative = false;
    if (*ptr == '-') {
        negative = true;
        ++ptr;
    } else if (*ptr == '+') {
        ++ptr;
    }
    double val = 0.0;
    bool hasDigits = false;
    while (*ptr >= '0' && *ptr <= '9') {
        val = val * 10.0 + static_cast<double>(*ptr - '0');
        hasDigits = true;
        ++ptr;
    }
    if (*ptr == '.') {
        ++ptr;
        double scale = 0.1;
        while (*ptr >= '0' && *ptr <= '9') {
            val += static_cast<double>(*ptr - '0') * scale;
            scale *= 0.1;
            hasDigits = true;
            ++ptr;
        }
    }
    if (!hasDigits) {
        ptr = start;
        return false;
    }
    out = negative ? -val : val;
    return true;
}

constexpr char kMipoLogoSvgPath[] =
    "M 263.500 333.702 C 260.838 334.114, 255.743 337.250, 252.294 340.598 C 251.631 341.242, 250.056 343.733, 248.794 346.134 "
    "L 246.500 350.500 246.233 513 C 245.971 672.904, 246.185 686, 249.071 686 C 249.582 686, 250 686.676, 250 687.502 "
    "C 250 690.290, 256.936 695.664, 262.810 697.428 C 267.609 698.869, 272.023 699.087, 291 698.818 "
    "C 313.224 698.504, 313.567 698.466, 319 695.759 C 325.655 692.443, 329.634 687.202, 331.012 679.937 "
    "C 331.617 676.745, 332 639.474, 332 583.709 C 332 495.114, 332.049 492.735, 333.856 494.369 "
    "C 334.876 495.293, 336.564 497.725, 337.606 499.774 C 338.648 501.823, 339.725 503.725, 340 504 "
    "C 340.524 504.524, 342.551 508.107, 345.656 513.999 C 346.670 515.924, 347.725 517.724, 348 517.999 "
    "C 348.275 518.275, 350.075 521.650, 352 525.500 C 353.925 529.350, 355.725 532.725, 356 533 "
    "C 356.275 533.275, 357.366 535.075, 358.425 537 C 359.483 538.925, 360.608 540.725, 360.925 541 "
    "C 361.241 541.275, 362.387 543.300, 363.472 545.500 C 364.556 547.700, 366.398 551.075, 367.564 553 "
    "C 369.619 556.391, 373.468 563.244, 378.331 572.171 C 379.628 574.552, 381.546 578.075, 382.594 579.999 "
    "C 383.642 581.924, 384.725 583.724, 385 584 C 385.275 584.276, 386.330 586.076, 387.344 588.001 "
    "C 390.448 593.890, 392.476 597.476, 393 598.001 C 393.529 598.530, 395.251 601.713, 400.304 611.500 "
    "C 404.743 620.098, 411.647 630.729, 414.111 632.759 C 415.273 633.717, 416.735 634.950, 417.362 635.500 "
    "C 417.988 636.050, 420.750 637.620, 423.500 638.988 C 430.409 642.426, 444.138 642.537, 451.195 639.212 "
    "C 453.777 637.995, 456.137 637, 456.438 637 C 457.169 637, 461.637 633.203, 465.244 629.516 "
    "C 466.850 627.875, 469.792 623.600, 471.782 620.016 C 473.771 616.432, 475.759 613.350, 476.200 613.167 "
    "C 476.640 612.983, 477 612.388, 477 611.844 C 477 611.301, 479.475 606.546, 482.500 601.279 "
    "C 485.525 596.012, 488 591.357, 488 590.934 C 488 590.512, 488.337 590.017, 488.750 589.833 "
    "C 489.465 589.516, 491.503 586.047, 494.822 579.500 C 495.659 577.850, 496.604 576.275, 496.922 575.999 "
    "C 497.240 575.724, 498.334 573.924, 499.353 571.999 C 501.599 567.758, 505.689 560.409, 509.926 553 "
    "C 511.656 549.975, 513.609 546.375, 514.265 545 C 514.922 543.625, 515.693 542.275, 515.980 542 "
    "C 516.266 541.725, 517.366 539.925, 518.425 538 C 519.483 536.075, 520.608 534.275, 520.925 534 "
    "C 521.241 533.725, 523.050 530.575, 524.945 527 C 526.839 523.425, 528.977 519.905, 529.695 519.179 "
    "C 530.769 518.091, 531 532.309, 531 599.376 L 531 680.894 533.291 685.197 "
    "C 536.145 690.556, 539.052 694, 540.722 694 C 541.425 694, 542 694.408, 542 694.906 "
    "C 542 695.404, 544.105 696.529, 546.678 697.406 C 550.365 698.662, 555.732 699, 572 699 "
    "C 596.804 699, 599.855 698.276, 607.577 690.553 C 613.680 684.450, 613.887 683.536, 614.035 662 "
    "C 614.094 653.475, 614.366 645.556, 614.641 644.402 C 614.916 643.248, 617.468 640.548, 620.312 638.402 "
    "C 623.156 636.256, 626.391 633.600, 627.499 632.500 C 628.607 631.400, 630.266 630.050, 631.184 629.500 "
    "C 632.103 628.950, 636.328 625.800, 640.572 622.500 L 648.290 616.500 713.366 616.229 "
    "C 754.088 616.059, 778.809 615.591, 779.421 614.979 C 779.960 614.440, 781.483 614, 782.807 614 "
    "C 785.397 614, 798.283 608.250, 798.833 606.848 C 799.017 606.382, 799.709 606, 800.371 606 "
    "C 801.632 606, 813.412 595.012, 816.001 591.421 C 819.943 585.953, 824 578.008, 824 575.755 "
    "C 824 575.010, 824.416 573.972, 824.925 573.450 C 827.474 570.831, 828 553.770, 828 473.651 "
    "C 828 395.098, 827.483 377.027, 825.097 372.171 C 824.645 371.252, 822.983 367.800, 821.403 364.500 "
    "C 815.061 351.253, 805.411 342.182, 791.515 336.404 L 784.530 333.500 674.916 333.500 "
    "C 599.661 333.500, 564.550 333.833, 562.901 334.563 C 554.992 338.065, 547.065 342.534, 544.193 345.108 "
    "C 540.842 348.113, 533 358.650, 533 360.148 C 533 360.597, 531.303 363.785, 529.230 367.232 "
    "C 527.156 370.680, 524.569 375.300, 523.480 377.500 C 522.391 379.700, 521.209 381.725, 520.854 382 "
    "C 520.498 382.275, 518.332 386.064, 516.039 390.420 C 510.453 401.034, 506.177 408.716, 503.342 413.230 "
    "C 502.054 415.282, 501 417.419, 501 417.980 C 501 418.541, 500.599 419, 500.108 419 "
    "C 499.618 419, 498.907 420.233, 498.529 421.740 C 498.151 423.247, 497.478 424.709, 497.033 424.990 "
    "C 496.588 425.270, 494.225 429.325, 491.780 434 C 486.724 443.672, 484.718 447.282, 484 448.001 "
    "C 483.725 448.276, 482.655 450.076, 481.623 452.001 C 480.590 453.925, 478.060 458.650, 476 462.500 "
    "C 473.940 466.350, 471.410 471.075, 470.377 472.999 C 469.345 474.924, 468.275 476.724, 468 477 "
    "C 467.725 477.276, 466.670 479.076, 465.656 481.001 C 462.552 486.890, 460.524 490.476, 460 491.001 "
    "C 459.725 491.276, 458.655 493.076, 457.623 495.001 C 456.590 496.925, 454.060 501.650, 452 505.500 "
    "C 449.940 509.350, 447.410 514.075, 446.377 515.999 C 442.827 522.617, 441.594 522.254, 436.953 513.221 "
    "C 435.054 509.524, 433.275 506.275, 433 506 C 432.725 505.725, 430.925 502.350, 429 498.500 "
    "C 427.075 494.650, 425.275 491.275, 425 490.999 C 424.725 490.724, 423.712 489.036, 422.750 487.249 "
    "C 421.788 485.462, 420.212 482.538, 419.250 480.751 C 418.288 478.964, 417.275 477.276, 417 477.001 "
    "C 416.725 476.725, 414.925 473.350, 413 469.500 C 411.075 465.650, 409.275 462.275, 409 462 "
    "C 408.476 461.476, 406.449 457.893, 403.344 452.001 C 402.330 450.076, 401.266 448.276, 400.980 448.001 "
    "C 400.693 447.725, 399.925 446.375, 399.271 445 C 398.617 443.625, 396.335 439.350, 394.199 435.500 "
    "C 392.062 431.650, 388.603 425.350, 386.511 421.500 C 384.418 417.650, 381.648 412.933, 380.353 411.018 "
    "C 379.059 409.103, 378 407.230, 378 406.857 C 378 406.241, 374.722 400.282, 366.802 386.500 "
    "C 365.222 383.750, 363.391 380.375, 362.735 379 C 362.078 377.625, 361.307 376.275, 361.020 375.999 "
    "C 360.425 375.426, 358.300 371.582, 352.855 361.226 C 344.617 345.556, 339.980 339.747, 332.500 335.724 "
    "C 328.674 333.666, 327.153 333.565, 297.500 333.404 C 280.450 333.312, 265.150 333.446, 263.500 333.702 "
    "M 584.518 378.240 C 582.878 378.835, 580.933 379.924, 580.196 380.661 C 579.460 381.397, 578.461 382, 577.977 382 "
    "C 577.492 382, 575.735 383.978, 574.071 386.396 C 567.643 395.740, 567.966 388.991, 568.246 508.146 "
    "C 568.443 592.084, 568.773 616.500, 569.709 616.500 C 571.049 616.500, 573.738 614.791, 578.408 610.970 "
    "C 580.109 609.579, 584.200 606.430, 587.500 603.973 C 590.800 601.516, 593.725 599.258, 594 598.956 "
    "C 594.275 598.654, 597.425 596.199, 601 593.500 C 604.575 590.801, 607.725 588.333, 608 588.016 "
    "C 609.561 586.212, 622.035 577.479, 625 576.113 C 628.079 574.694, 636.919 574.440, 698.500 574 "
    "C 764.791 573.526, 768.680 573.400, 771.889 571.608 C 776.294 569.147, 784 561.534, 784 559.641 "
    "C 784 558.830, 784.563 557.979, 785.250 557.750 C 786.236 557.421, 786.500 540.047, 786.500 475.345 "
    "C 786.500 398.595, 786.388 393.245, 784.750 391.607 C 783.788 390.645, 783 389.540, 783 389.151 "
    "C 783 387.410, 776.621 381.727, 772.139 379.476 L 767.210 377 677.355 377.079 "
    "C 615.618 377.133, 586.567 377.496, 584.518 378.240 "
    "M 627 410.365 C 621.345 412.231, 618.798 413.932, 613.436 419.426 C 601.301 431.860, 602.404 451.536, 615.919 463.731 "
    "C 619.993 467.407, 624.888 470, 627.752 470 C 628.824 470, 631.184 470.517, 632.996 471.148 "
    "C 635.361 471.973, 637.166 472, 639.395 471.243 C 641.103 470.664, 644.264 469.887, 646.420 469.518 "
    "C 649.439 469, 651.756 467.428, 656.507 462.673 C 664.992 454.181, 666.500 450.678, 666.500 439.459 "
    "C 666.500 430.900, 666.314 430.110, 663 424.611 C 655.377 411.960, 640.276 405.984, 627 410.365 "
    "M 713.542 410.729 C 708.617 411.980, 702.326 417.672, 694.455 428 C 691.730 431.575, 688.600 435.408, 687.500 436.519 "
    "C 686.400 437.629, 682.800 441.904, 679.500 446.019 C 676.200 450.133, 672.042 455.075, 670.259 457 "
    "C 668.476 458.925, 667.013 460.769, 667.009 461.097 C 667.004 461.425, 666.212 462.600, 665.250 463.707 "
    "C 659.916 469.842, 653.980 476.890, 649 483 C 647.250 485.147, 645.072 487.791, 644.159 488.876 "
    "C 643.247 489.960, 641.375 492.289, 640 494.051 C 638.625 495.813, 636.375 498.457, 635 499.927 "
    "C 633.625 501.397, 631.314 504.152, 629.863 506.050 C 628.413 507.947, 626.237 510.625, 625.028 512 "
    "C 623.819 513.375, 621.855 515.776, 620.665 517.336 C 619.474 518.896, 618.034 520.696, 617.464 521.336 "
    "C 606.817 533.292, 609.172 539, 624.751 539 C 630.115 539, 633.797 538.461, 636.096 537.341 "
    "C 640.203 535.338, 647.464 528.127, 655.532 518.037 C 658.814 513.932, 662.175 509.827, 663 508.915 "
    "C 663.825 508.002, 666.525 504.676, 669 501.524 C 671.475 498.371, 674.995 494.151, 676.823 492.146 "
    "C 678.651 490.141, 680.901 487.375, 681.823 486 C 682.745 484.625, 684.713 482.150, 686.197 480.500 "
    "C 688.577 477.852, 692.438 473.272, 699.264 465 C 700.399 463.625, 702.491 461.091, 703.914 459.369 "
    "C 705.336 457.647, 708.075 454.297, 710 451.925 C 711.925 449.552, 714.175 446.903, 715 446.038 "
    "C 715.825 445.173, 718.063 442.448, 719.974 439.982 C 721.885 437.517, 723.700 435.275, 724.007 435 "
    "C 726.556 432.720, 735.983 420.629, 736.512 418.962 C 737.617 415.482, 735.258 411.302, 731.799 410.610 "
    "C 728.306 409.911, 716.457 409.989, 713.542 410.729 "
    "M 633.595 429.744 C 632.547 429.998, 630.522 431.289, 629.095 432.613 C 626.995 434.560, 626.500 435.936, 626.500 439.831 "
    "C 626.500 444.748, 627.233 446.014, 631.973 449.291 C 635.528 451.748, 638.040 451.416, 642.272 447.927 "
    "C 645.548 445.227, 646 444.320, 646 440.443 C 646 433.511, 639.869 428.223, 633.595 429.744 "
    "M 704.500 480.886 C 698.381 483.735, 690 491.591, 690 494.478 C 690 495.315, 689.627 496, 689.172 496 "
    "C 688.121 496, 686 505.067, 686 509.562 C 686 513.755, 688.126 522, 689.207 522 C 689.643 522, 690 522.685, 690 523.522 "
    "C 690 526.169, 697.846 533.683, 703.704 536.647 C 708.535 539.092, 710.498 539.497, 717.421 539.481 "
    "C 724.703 539.463, 726.092 539.131, 731.500 536.114 C 734.800 534.273, 738.850 531.007, 740.500 528.856 "
    "C 742.150 526.705, 743.993 524.384, 744.596 523.698 C 746.684 521.322, 748.275 511.905, 747.630 505.737 "
    "C 746.433 494.282, 740.241 485.798, 729.536 480.944 C 720.756 476.963, 712.964 476.945, 704.500 480.886 "
    "M 710.077 502.077 C 702.303 509.850, 709.778 521.022, 720.772 518.061 C 727.303 516.303, 729.132 508.484, 724.449 502.344 "
    "C 722.242 499.451, 721.309 499, 717.526 499 C 713.977 499, 712.574 499.579, 710.077 502.077";

const QPainterPath &mipoLogoPath()
{
    static const QPainterPath cachedPath = []() {
        QPainterPath path;
        path.setFillRule(Qt::OddEvenFill);
        const char *ptr = kMipoLogoSvgPath;
        char cmd = 0;
        bool hasSubpath = false;
        while (true) {
            skipSvgSeparators(ptr);
            if (*ptr == '\0') break;
            if ((*ptr >= 'A' && *ptr <= 'Z') || (*ptr >= 'a' && *ptr <= 'z')) {
                cmd = *ptr++;
            } else if (cmd == 0) {
                break;
            }
            if (cmd == 'M') {
                qreal x = 0.0, y = 0.0;
                if (!readSvgNumber(ptr, x) || !readSvgNumber(ptr, y)) break;
                if (hasSubpath) path.closeSubpath();
                path.moveTo(x, y);
                hasSubpath = true;
                while (startsSvgNumber(ptr)) {
                    qreal lx = 0.0, ly = 0.0;
                    if (!readSvgNumber(ptr, lx) || !readSvgNumber(ptr, ly)) break;
                    path.lineTo(lx, ly);
                }
                cmd = 'L';
            } else if (cmd == 'L') {
                while (startsSvgNumber(ptr)) {
                    qreal lx = 0.0, ly = 0.0;
                    if (!readSvgNumber(ptr, lx) || !readSvgNumber(ptr, ly)) break;
                    path.lineTo(lx, ly);
                }
            } else if (cmd == 'C') {
                while (startsSvgNumber(ptr)) {
                    qreal x1 = 0.0, y1 = 0.0, x2 = 0.0, y2 = 0.0, x = 0.0, y = 0.0;
                    if (!readSvgNumber(ptr, x1) || !readSvgNumber(ptr, y1) ||
                        !readSvgNumber(ptr, x2) || !readSvgNumber(ptr, y2) ||
                        !readSvgNumber(ptr, x) || !readSvgNumber(ptr, y)) {
                        break;
                    }
                    path.cubicTo(x1, y1, x2, y2, x, y);
                }
            } else {
                break;
            }
        }
        if (hasSubpath) path.closeSubpath();
        return path;
    }();
    return cachedPath;
}

QPainterPath scaledMipoLogoPath(const QRectF &targetRect)
{
    const QPainterPath &logo = mipoLogoPath();
    const QRectF bounds = logo.boundingRect();
    if (bounds.isEmpty() || targetRect.isEmpty()) return {};

    const qreal scale = qMin(targetRect.width() / bounds.width(), targetRect.height() / bounds.height());
    const qreal drawnW = bounds.width() * scale;
    const qreal drawnH = bounds.height() * scale;
    const qreal offsetX = targetRect.left() + (targetRect.width() - drawnW) * 0.5;
    const qreal offsetY = targetRect.top() + (targetRect.height() - drawnH) * 0.5;

    QTransform tx;
    tx.translate(offsetX, offsetY);
    tx.scale(scale, scale);
    tx.translate(-bounds.left(), -bounds.top());
    return tx.map(logo);
}

} // namespace

namespace StandaloneApp {

QString sanitizedBundleSlug(const QString &appId)
{
    QString slug = appId.trimmed().toLower();
    slug.replace(QRegularExpression(QStringLiteral("[^a-z0-9._-]")), QStringLiteral("-"));
    slug.replace(QRegularExpression(QStringLiteral("-{2,}")), QStringLiteral("-"));
    slug.remove(QRegularExpression(QStringLiteral("^[.-]+|[.-]+$")));
    if (slug.isEmpty()) slug = QStringLiteral("app");
    return slug;
}

#ifndef MIPO_APP_IDENTIFIER
#  define MIPO_APP_IDENTIFIER "dev.mipo.core"
#endif

QString bundleIdentifierForApp(const QString &appId)
{
    QString ident = sanitizedBundleSlug(appId);
    ident.replace(QLatin1Char('_'), QLatin1Char('-'));
    return QStringLiteral(MIPO_APP_IDENTIFIER ".standalone.") + ident;
}

QString windowsAppUserModelId(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || trimmed == QLatin1String("mipo.memory")) {
        return QStringLiteral(MIPO_APP_IDENTIFIER ".memory");
    }
    return bundleIdentifierForApp(trimmed);
}

QString linuxDesktopId(const QString &appId)
{
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || trimmed == QLatin1String("mipo.memory")) {
        return QStringLiteral("mipo-ai");
    }
    return QStringLiteral("mipo-") + sanitizedBundleSlug(trimmed);
}

QString instanceServerNameForApp(const QString &appId)
{
#ifdef Q_OS_WIN
    const QByteArray homeKey = QDir::cleanPath(QDir::homePath()).toLower().toUtf8();
#else
    const QByteArray homeKey = QDir::cleanPath(QDir::homePath()).toUtf8();
#endif
    const QString userHash = QString::fromLatin1(
        QCryptographicHash::hash(homeKey, QCryptographicHash::Sha256).toHex().left(12));
    const QString trimmed = appId.trimmed();
    if (trimmed.isEmpty() || trimmed == QLatin1String("mipo.memory")) {
        return QStringLiteral("mipo-main-") + userHash;
    }
    const QString appHash = QString::fromLatin1(
        QCryptographicHash::hash(trimmed.toUtf8(), QCryptographicHash::Sha256).toHex().left(12));
    return QStringLiteral("mipo-app-") + appHash + QStringLiteral("-") + userHash;
}

QString buildStandaloneRelaunchCommand(const QString &hostExecutablePath,
                                       const QString &appId,
                                       bool newWindow)
{
    const QString cleanExe = QDir::toNativeSeparators(hostExecutablePath.trimmed());
    if (cleanExe.isEmpty() || appId.trimmed().isEmpty()) return {};
    QString cmd = QLatin1Char('"') + cleanExe + QStringLiteral("\" --standalone-app ") + appId.trimmed();
    if (newWindow) {
        cmd += QStringLiteral(" --new-window");
    }
    return cmd;
}

QString sanitizedFileName(const QString &displayName, const QString &fallbackSlug)
{
    QString clean = displayName.trimmed();
    clean.remove(QRegularExpression(QStringLiteral("[/\\\\:*?\"<>|\\r\\n\\t]")));
    clean.remove(QRegularExpression(QStringLiteral("^\\.+|\\.+\\s*$")));
    clean = clean.simplified();
    if (clean.isEmpty()) clean = fallbackSlug.isEmpty() ? QStringLiteral("App") : fallbackSlug;
    return clean;
}

QString shortcutDisplayTitle(const QString &displayName, const QString &fallbackSlug)
{
    const QString clean = sanitizedFileName(displayName, fallbackSlug);
    if (clean.startsWith(QStringLiteral("MIPO"), Qt::CaseInsensitive)) {
        return clean;
    }
    return QStringLiteral("MIPO ") + clean;
}

QString standaloneAppsDir()
{
    const QString envDir = qEnvironmentVariable("MIPO_STANDALONE_APPS_DIR").trimmed();
    if (!envDir.isEmpty()) return envDir;
    if (QStandardPaths::isTestModeEnabled()) {
        return QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
            .filePath(QStringLiteral("standalone-apps"));
    }
#ifdef Q_OS_MACOS
    return QDir::homePath() + QStringLiteral("/Applications/MIPO Apps");
#elif defined(Q_OS_WIN)
    const QString appsLoc = QStandardPaths::writableLocation(QStandardPaths::ApplicationsLocation);
    return QDir(appsLoc.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) : appsLoc)
        .filePath(QStringLiteral("MIPO Apps"));
#else
    const QString appsLoc = QStandardPaths::writableLocation(QStandardPaths::ApplicationsLocation);
    if (!appsLoc.isEmpty()) return appsLoc;
    return QDir::homePath() + QStringLiteral("/.local/share/applications");
#endif
}

QString standaloneDesktopDir()
{
    const QString envDir = qEnvironmentVariable("MIPO_STANDALONE_DESKTOP_DIR").trimmed();
    if (!envDir.isEmpty()) return envDir;
    if (QStandardPaths::isTestModeEnabled()) {
        return QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
            .filePath(QStringLiteral("standalone-desktop"));
    }
    const QString desktop = QStandardPaths::writableLocation(QStandardPaths::DesktopLocation);
    return desktop.isEmpty() ? (QDir::homePath() + QStringLiteral("/Desktop")) : desktop;
}

QString standaloneRuntimeDir()
{
    const QString envDir = qEnvironmentVariable("MIPO_STANDALONE_RUNTIME_DIR").trimmed();
    if (!envDir.isEmpty()) return envDir;
    return QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
        .filePath(QStringLiteral("standalone-runtime"));
}

QString standaloneIndexPath()
{
    return QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation))
        .filePath(QStringLiteral("standalone-shortcuts.json"));
}

QVariantMap readBundleMetadata(const QString &executablePath)
{
    const QString trimmed = executablePath.trimmed();
    if (trimmed.isEmpty()) return {};
    const QDir exeDir = QFileInfo(trimmed).absoluteDir();
    const QString metaPath = QDir(exeDir.filePath(QStringLiteral("../Resources")))
        .filePath(QStringLiteral("mipo-standalone.json"));
    QFile file(metaPath);
    if (!file.open(QIODevice::ReadOnly)) return {};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    return doc.isObject() ? doc.object().toVariantMap() : QVariantMap{};
}

BrandPalette appBrandPalette(const QString &appId, const QString &category)
{
    const QString id = appId.trimmed().toLower();
    if (id == QStringLiteral("mipo.memory")) {
        return {QStringLiteral("#3D5AF1"), QStringLiteral("#6382FF"),
                QStringLiteral("#2338A8"), QStringLiteral("#3D5AF1"), QStringLiteral("#F5C469"),
                QStringLiteral("#9BB4FF")};
    }
    if (id == QStringLiteral("mipo.chromium") || id == QStringLiteral("mipo.browser")
        || id == QStringLiteral("com.mipo.browser")) {
        return {QStringLiteral("#2D6BE4"), QStringLiteral("#5C94FF"),
                QStringLiteral("#1D479E"), QStringLiteral("#2D6BE4"), QStringLiteral("#68A8FF"),
                QStringLiteral("#9AC0FF")};
    }
    if (id == QStringLiteral("mipo.design")) {
        return {QStringLiteral("#5A5CE0"), QStringLiteral("#8589FF"),
                QStringLiteral("#3B3DA6"), QStringLiteral("#5A5CE0"), QStringLiteral("#8E95FF"),
                QStringLiteral("#B8BCFF")};
    }
    if (id == QStringLiteral("mipo.mindmap")) {
        return {QStringLiteral("#3366DC"), QStringLiteral("#6992FA"),
                QStringLiteral("#20459E"), QStringLiteral("#3366DC"), QStringLiteral("#6382FF"),
                QStringLiteral("#9FB9FF")};
    }
    if (id == QStringLiteral("mipo.photo")) {
        return {QStringLiteral("#6562E8"), QStringLiteral("#9290FF"),
                QStringLiteral("#4340AD"), QStringLiteral("#6562E8"), QStringLiteral("#9A98FF"),
                QStringLiteral("#C2C0FF")};
    }
    if (id == QStringLiteral("mipo.solidcraft")) {
        return {QStringLiteral("#2B78D6"), QStringLiteral("#5CA2FA"),
                QStringLiteral("#1C5196"), QStringLiteral("#2B78D6"), QStringLiteral("#68A8FF"),
                QStringLiteral("#9DC8FF")};
    }
    if (id == QStringLiteral("mipo.openide")) {
        return {QStringLiteral("#4658DF"), QStringLiteral("#7687FA"),
                QStringLiteral("#2D3AA3"), QStringLiteral("#4658DF"), QStringLiteral("#7B97FF"),
                QStringLiteral("#ABB8FF")};
    }
    if (id == QStringLiteral("mipo.devproxy")) {
        return {QStringLiteral("#4E5CE6"), QStringLiteral("#7C8BFF"),
                QStringLiteral("#323CA8"), QStringLiteral("#4E5CE6"), QStringLiteral("#818CF8"),
                QStringLiteral("#B0BAFF")};
    }
    if (id == QStringLiteral("mipo.remote")) {
        return {QStringLiteral("#2E74C8"), QStringLiteral("#5E9EE8"),
                QStringLiteral("#1D4F8E"), QStringLiteral("#2E74C8"), QStringLiteral("#6CAEF5"),
                QStringLiteral("#A3CDF8")};
    }
    if (id == QStringLiteral("mipo.loadtest")) {
        return {QStringLiteral("#B88224"), QStringLiteral("#E5B75B"),
                QStringLiteral("#7D5512"), QStringLiteral("#B88224"), QStringLiteral("#F5C469"),
                QStringLiteral("#FBE0A3")};
    }
    if (id == QStringLiteral("mipo.sniffer")) {
        return {QStringLiteral("#2C7CC4"), QStringLiteral("#5AA6E6"),
                QStringLiteral("#1B558A"), QStringLiteral("#2C7CC4"), QStringLiteral("#6BB4F0"),
                QStringLiteral("#A4D2F8")};
    }
    if (id == QStringLiteral("mipo.concat")) {
        return {QStringLiteral("#365EEB"), QStringLiteral("#6A8CFF"),
                QStringLiteral("#223FA8"), QStringLiteral("#365EEB"), QStringLiteral("#7496FF"),
                QStringLiteral("#A6BDFF")};
    }
    if (id == QStringLiteral("mipo.gcompute")) {
        return {QStringLiteral("#4268F0"), QStringLiteral("#7496FF"),
                QStringLiteral("#2946AD"), QStringLiteral("#4268F0"), QStringLiteral("#809FFF"),
                QStringLiteral("#AEC4FF")};
    }
    if (id == QStringLiteral("mipo.appguard")) {
        return {QStringLiteral("#0E7C6B"), QStringLiteral("#2DD4BF"),
                QStringLiteral("#085449"), QStringLiteral("#0E7C6B"), QStringLiteral("#34D399"),
                QStringLiteral("#99F6E4")};
    }
    if (id == QStringLiteral("mipo.emulator")) {
        return {QStringLiteral("#169873"), QStringLiteral("#3CD3A4"),
                QStringLiteral("#0E6B51"), QStringLiteral("#169873"), QStringLiteral("#4BE3B4"),
                QStringLiteral("#9CF2D5")};
    }
    if (id == QStringLiteral("mipo.devstack")) {
        return {QStringLiteral("#0D9488"), QStringLiteral("#2DD4BF"),
                QStringLiteral("#0F766E"), QStringLiteral("#0D9488"), QStringLiteral("#14B8A6"),
                QStringLiteral("#99F6E4")};
    }
    if (id == QStringLiteral("mipo.openstore")) {
        return {QStringLiteral("#4F46E5"), QStringLiteral("#818CF8"),
                QStringLiteral("#3730A3"), QStringLiteral("#4F46E5"), QStringLiteral("#6366F1"),
                QStringLiteral("#C7D2FE")};
    }
    if (id == QStringLiteral("mipo.streamtv")) {
        return {QStringLiteral("#E11D48"), QStringLiteral("#F43F5E"),
                QStringLiteral("#9F1239"), QStringLiteral("#E11D48"), QStringLiteral("#FB7185"),
                QStringLiteral("#FECDD3")};
    }

    static const BrandPalette kThirdPartyPalette[] = {
        {QStringLiteral("#3D5AF1"), QStringLiteral("#6382FF"),
         QStringLiteral("#2338A8"), QStringLiteral("#3D5AF1"), QStringLiteral("#7B97FF"), QStringLiteral("#A8B9F8")},
        {QStringLiteral("#5A5CE0"), QStringLiteral("#8E95FF"),
         QStringLiteral("#3B3DA6"), QStringLiteral("#5A5CE0"), QStringLiteral("#A3A8FF"), QStringLiteral("#C5C9FF")},
        {QStringLiteral("#2B6BE0"), QStringLiteral("#68A8FF"),
         QStringLiteral("#1B4799"), QStringLiteral("#2B6BE0"), QStringLiteral("#85BAFF"), QStringLiteral("#B3D4FF")},
        {QStringLiteral("#B87A14"), QStringLiteral("#F5C469"),
         QStringLiteral("#7D5512"), QStringLiteral("#B87A14"), QStringLiteral("#F7CF82"), QStringLiteral("#FBE0A3")},
        {QStringLiteral("#3366DC"), QStringLiteral("#6992FA"),
         QStringLiteral("#20459E"), QStringLiteral("#3366DC"), QStringLiteral("#82A4FC"), QStringLiteral("#B2C8FE")},
        {QStringLiteral("#4E5CE6"), QStringLiteral("#7C8BFF"),
         QStringLiteral("#323CA8"), QStringLiteral("#4E5CE6"), QStringLiteral("#95A2FF"), QStringLiteral("#BDC4FF")},
        {QStringLiteral("#2E74C8"), QStringLiteral("#5E9EE8"),
         QStringLiteral("#1D4F8E"), QStringLiteral("#2E74C8"), QStringLiteral("#7BB3F0"), QStringLiteral("#ADD2FA")},
        {QStringLiteral("#4658DF"), QStringLiteral("#7687FA"),
         QStringLiteral("#2D3AA3"), QStringLiteral("#4658DF"), QStringLiteral("#8F9DFC"), QStringLiteral("#BBC3FE")},
    };

    const QString hashSeed = !id.isEmpty() ? id : category.trimmed().toLower();
    if (hashSeed.isEmpty()) {
        return kThirdPartyPalette[3];
    }
    const QByteArray digest = QCryptographicHash::hash(hashSeed.toUtf8(), QCryptographicHash::Sha256);
    const quint32 idxHash = (static_cast<quint8>(digest[0]) << 8) | static_cast<quint8>(digest[1]);
    return kThirdPartyPalette[idxHash % (sizeof(kThirdPartyPalette) / sizeof(kThirdPartyPalette[0]))];
}

QImage renderAppIcon(const QString &appId,
                     const QString &iconName,
                     const QString &category,
                     const QString &displayName,
                     int size)
{
    Q_UNUSED(iconName);
    const int px = qBound(16, size, 1024);
    QImage image(px, px, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);

    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing, true);
    p.setRenderHint(QPainter::TextAntialiasing, true);
    p.setRenderHint(QPainter::SmoothPixmapTransform, true);
    p.scale(static_cast<qreal>(px) / 256.0, static_cast<qreal>(px) / 256.0);

    const BrandPalette palette = appBrandPalette(appId, category);
    const QColor cPrimary(palette.primary);
    const QColor cStart(palette.gradientStart);
    const QColor cMid(palette.gradientMid);
    const QColor cEnd(palette.gradientEnd);
    const QColor cGlow(palette.glow);

    auto blendWhite = [](const QColor &accent, qreal ratio) {
        const int r = qRound(255.0 * (1.0 - ratio) + accent.red() * ratio);
        const int g = qRound(255.0 * (1.0 - ratio) + accent.green() * ratio);
        const int b = qRound(255.0 * (1.0 - ratio) + accent.blue() * ratio);
        return QColor(r, g, b);
    };

    // Dark obsidian-navy glassmorphic squircle matching official brand logo.
    // - macOS: follow Apple HIG 82% icon safe area (210x210 inside 256x256,
    //   23px transparent margin on every side) so external sub-app Dock icons match
    //   mipo-ai.icns and other native macOS apps instead of appearing oversized.
    // - Windows: match frontend-qt/assets/mipo-ai.ico pixel geometry (256x256 full-bleed
    //   tile, 32px corner radius, zero outer margin/shadow) so sub-app icons sit at identical
    //   size and corner curvature next to MIPO HUB on Windows taskbar, desktop, and system tray.
#ifdef Q_OS_MACOS
    const QRectF tileRect(23.0, 23.0, 210.0, 210.0);
    const qreal tileRadius = 47.0;
    const bool drawOuterShadow = true;
    const QRectF shadowRect(23.0, 26.5, 210.0, 210.0);
    const QColor shadowColor(0, 0, 0, 56);
    const qreal rimWidth = 3.2;
#elif defined(Q_OS_WIN)
    const QRectF tileRect(0.0, 0.0, 256.0, 256.0);
    const qreal tileRadius = 32.0;
    const bool drawOuterShadow = false;
    const QRectF shadowRect;
    const QColor shadowColor(Qt::transparent);
    const qreal rimWidth = 3.2;
#else
    const QRectF tileRect(6.0, 6.0, 244.0, 244.0);
    const qreal tileRadius = 36.0;
    const bool drawOuterShadow = false;
    const QRectF shadowRect;
    const QColor shadowColor(Qt::transparent);
    const qreal rimWidth = 3.6;
#endif
    QPainterPath tilePath;
    tilePath.addRoundedRect(tileRect, tileRadius, tileRadius);

    if (drawOuterShadow) {
        QPainterPath shadowPath;
        shadowPath.addRoundedRect(shadowRect, tileRadius, tileRadius);
        p.fillPath(shadowPath, shadowColor);
    }

    QLinearGradient bg(tileRect.topLeft(), tileRect.bottomRight());
    bg.setColorAt(0.0, QColor(QStringLiteral("#0d1428")));
    bg.setColorAt(0.52, QColor(QStringLiteral("#101830")));
    bg.setColorAt(1.0, QColor(QStringLiteral("#0a1428")));

    p.save();
    p.setClipPath(tilePath);
    p.fillPath(tilePath, bg);

    // Scale internal artwork proportionally into tileRect so both macOS (210px HIG)
    // and Windows/Linux (228px) share identical balanced visual margins.
    const qreal innerScale = tileRect.width() / 228.0;
    p.translate(tileRect.center());
    p.scale(innerScale, innerScale);
    p.translate(-128.0, -126.0);

    // Top-left warm amber-gold corner glow + bottom-right sub-app signature hue bloom
    const QRectF artBounds(14.0, 12.0, 228.0, 228.0);
    QRadialGradient goldBloom(QPointF(38, 36), 152);
    goldBloom.setColorAt(0.0, QColor(251, 191, 36, 98));
    goldBloom.setColorAt(0.55, QColor(245, 158, 11, 28));
    goldBloom.setColorAt(1.0, QColor(245, 158, 11, 0));
    p.fillRect(artBounds, goldBloom);

    QRadialGradient hueBloom(QPointF(214, 214), 168);
    hueBloom.setColorAt(0.0, QColor(cGlow.red(), cGlow.green(), cGlow.blue(), 132));
    hueBloom.setColorAt(0.5, QColor(cPrimary.red(), cPrimary.green(), cPrimary.blue(), 58));
    hueBloom.setColorAt(1.0, QColor(cPrimary.red(), cPrimary.green(), cPrimary.blue(), 0));
    p.fillRect(artBounds, hueBloom);

    // Tilted orbital ring & luminous orb behind the white M% monogram
    const QString captionText = displayName.trimmed();
    const bool showCaption = (px >= 32 && !captionText.isEmpty());
    const qreal orbitCy = showCaption ? 96.0 : 126.0;

    p.save();
    p.translate(128.0, orbitCy);
    p.rotate(-17.0);
    QLinearGradient orbitGrad(QPointF(-86, 16), QPointF(86, -16));
    orbitGrad.setColorAt(0.0, QColor(253, 230, 138, 225));
    orbitGrad.setColorAt(0.45, QColor(cGlow.red(), cGlow.green(), cGlow.blue(), 155));
    orbitGrad.setColorAt(1.0, QColor(cStart.red(), cStart.green(), cStart.blue(), 220));
    p.setPen(QPen(QBrush(orbitGrad), 4.8, Qt::SolidLine, Qt::RoundCap));
    p.setBrush(Qt::NoBrush);
    p.drawEllipse(QPointF(0, 0), 86.0, 30.0);

    QRadialGradient orbHalo(QPointF(-52, 24), 15.0);
    orbHalo.setColorAt(0.0, QColor(254, 243, 199, 255));
    orbHalo.setColorAt(0.45, QColor(251, 191, 36, 175));
    orbHalo.setColorAt(1.0, QColor(251, 191, 36, 0));
    p.setPen(Qt::NoPen);
    p.setBrush(orbHalo);
    p.drawEllipse(QPointF(-52, 24), 15.0, 15.0);
    p.setBrush(QColor(QStringLiteral("#FFFBEB")));
    p.drawEllipse(QPointF(-52, 24), 5.6, 5.6);
    p.restore();

    // Centerpiece: Official white M% monogram (balanced breathing room inside tile)
    const QRectF logoRect = showCaption
        ? QRectF(53, 44, 150, 94)
        : QRectF(42, 62, 172, 124);
    const QPainterPath logoPath = scaledMipoLogoPath(logoRect);
    p.fillPath(logoPath.translated(0, 3), QColor(0, 0, 0, 96));
    p.fillPath(logoPath, Qt::white);

    if (showCaption) {
        const QRectF captionRect(32, 160, 192, 50);
        QLinearGradient captionGrad(captionRect.topLeft(), captionRect.bottomRight());
        captionGrad.setColorAt(0.0, QColor(cStart.red(), cStart.green(), cStart.blue(), 210));
        captionGrad.setColorAt(1.0, QColor(cMid.red(), cMid.green(), cMid.blue(), 230));
        p.setPen(QPen(QColor(255, 255, 255, 115), 1.8));
        p.setBrush(captionGrad);
        p.drawRoundedRect(captionRect, 16, 16);

        QFont captionFont(QStringLiteral("PingFang SC"));
        captionFont.setStyleHint(QFont::SansSerif);
        captionFont.setBold(true);
        const qsizetype textLen = captionText.size();
        int fontPx = 33;
        if (textLen >= 7) fontPx = 18;
        else if (textLen >= 5) fontPx = 22;
        else if (textLen == 4) fontPx = 26;
        else if (textLen == 3) fontPx = 30;
        captionFont.setPixelSize(fontPx);
        QFontMetricsF fm(captionFont);
        while (fontPx > 14 && fm.horizontalAdvance(captionText) > 172.0) {
            fontPx -= 2;
            captionFont.setPixelSize(fontPx);
            fm = QFontMetricsF(captionFont);
        }
        const QString fittedCaption = fm.elidedText(captionText, Qt::ElideRight, 174.0);
        p.setFont(captionFont);
        p.setPen(Qt::white);
        p.drawText(captionRect, Qt::AlignCenter, fittedCaption);
    }

    p.restore();

    // Inset glowing gold-to-accent squircle rim strictly inside tileRect so the
    // outer stroke never inflates the icon beyond the 210x210 macOS HIG safe box.
    const qreal rimInset = rimWidth * 0.5;
    QPainterPath rimPath;
    rimPath.addRoundedRect(tileRect.adjusted(rimInset, rimInset, -rimInset, -rimInset),
                           qMax(0.0, tileRadius - rimInset),
                           qMax(0.0, tileRadius - rimInset));
    QLinearGradient rimGrad(tileRect.topLeft(), tileRect.bottomRight());
    rimGrad.setColorAt(0.0, QColor(QStringLiteral("#FDE68A")));
    rimGrad.setColorAt(0.32, QColor(245, 158, 11, 180));
    rimGrad.setColorAt(0.68, QColor(cGlow.red(), cGlow.green(), cGlow.blue(), 205));
    rimGrad.setColorAt(1.0, cStart);
    p.setPen(QPen(QBrush(rimGrad), rimWidth));
    p.setBrush(Qt::NoBrush);
    p.drawPath(rimPath);

    p.end();
    return image;
}

QByteArray renderAppIconPng(const QString &appId,
                            const QString &iconName,
                            const QString &category,
                            const QString &displayName,
                            int size)
{
    const QImage image = renderAppIcon(appId, iconName, category, displayName, size);
    QByteArray png;
    QBuffer buffer(&png);
    buffer.open(QIODevice::WriteOnly);
    image.save(&buffer, "PNG");
    return png;
}

} // namespace StandaloneApp
