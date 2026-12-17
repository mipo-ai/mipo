#include "terminalcanvas.h"

#include <QClipboard>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QWheelEvent>

#include <algorithm>
#include <cmath>

namespace {

QString defaultMonoFontFamily()
{
#ifdef Q_OS_MACOS
    return QStringLiteral("Menlo");
#elif defined(Q_OS_WIN)
    return QStringLiteral("Consolas");
#else
    return QStringLiteral("DejaVu Sans Mono");
#endif
}

} // namespace

TerminalCanvas::TerminalCanvas(QQuickItem *parent)
    : QQuickPaintedItem(parent)
    , fontFamily_(defaultMonoFontFamily())
{
    setFlag(ItemAcceptsInputMethod, true);
    setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton);
    setActiveFocusOnTab(true);
    setClip(true);
    setAntialiasing(false);

    blinkTimer_ = new QTimer(this);
    blinkTimer_->setInterval(560);
    connect(blinkTimer_, &QTimer::timeout, this, [this]() {
        if (hasActiveFocus() && cursorVisible_) {
            cursorBlinkOn_ = !cursorBlinkOn_;
            update();
        }
    });
    blinkTimer_->start();

    repaintTimer_ = new QTimer(this);
    repaintTimer_->setSingleShot(true);
    repaintTimer_->setInterval(12);
    connect(repaintTimer_, &QTimer::timeout, this, [this]() {
        repaintPending_ = false;
        update();
    });

    applyPalette();
    updateMetrics();
    resetTerminalState(true);
}

void TerminalCanvas::setSessionId(const QString &id)
{
    if (sessionId_ == id) return;
    sessionId_ = id;
    emit sessionIdChanged();
}

void TerminalCanvas::setFontFamily(const QString &family)
{
    const QString cleaned = family.trimmed().isEmpty() ? defaultMonoFontFamily() : family.trimmed();
    if (fontFamily_ == cleaned) return;
    fontFamily_ = cleaned;
    updateMetrics();
    emit fontChanged();
}

void TerminalCanvas::setFontSize(int px)
{
    const int clamped = std::clamp(px, 9, 28);
    if (fontSize_ == clamped) return;
    fontSize_ = clamped;
    updateMetrics();
    emit fontChanged();
}

void TerminalCanvas::setThemeName(const QString &theme)
{
    const QString cleaned = theme.trimmed().isEmpty() ? QStringLiteral("auto") : theme.trimmed().toLower();
    if (themeName_ == cleaned) return;
    themeName_ = cleaned;
    applyPalette();
    emit themeChanged();
    update();
}

void TerminalCanvas::setDarkMode(bool dark)
{
    if (darkMode_ == dark) return;
    darkMode_ = dark;
    applyPalette();
    emit themeChanged();
    update();
}

bool TerminalCanvas::hasSelection() const
{
    return selectionActive_ && (selAnchorRow_ != selEndRow_ || selAnchorCol_ != selEndCol_);
}

void TerminalCanvas::applyPalette()
{
    QString effective = themeName_;
    if (effective == QStringLiteral("auto")) {
        effective = darkMode_ ? QStringLiteral("obsidian") : QStringLiteral("light");
    }

    auto setAnsi = [&](std::initializer_list<const char *> hexes) {
        int i = 0;
        for (const char *h : hexes) {
            if (i < 16) ansiColors_[i++] = QColor(QLatin1String(h));
        }
    };

    if (effective == QStringLiteral("light")) {
        bgColor_ = QColor("#FAFBFD");
        fgColor_ = QColor("#182033");
        cursorColor_ = QColor("#3D5AF1");
        selectionColor_ = QColor(61, 90, 241, 68);
        setAnsi({
            "#1E293B", "#DC2626", "#16A34A", "#CA8A04",
            "#2563EB", "#9333EA", "#0891B2", "#64748B",
            "#475569", "#EF4444", "#22C55E", "#EAB308",
            "#3B82F6", "#A855F7", "#06B6D4", "#0F172A"
        });
    } else if (effective == QStringLiteral("catppuccin")) {
        bgColor_ = QColor("#1E1E2E");
        fgColor_ = QColor("#CDD6F4");
        cursorColor_ = QColor("#F5E0DC");
        selectionColor_ = QColor(137, 180, 250, 82);
        setAnsi({
            "#45475A", "#F38BA8", "#A6E3A1", "#F9E2AF",
            "#89B4FA", "#F5C2E7", "#94E2D5", "#BAC2DE",
            "#585B70", "#F38BA8", "#A6E3A1", "#F9E2AF",
            "#89B4FA", "#F5C2E7", "#94E2D5", "#A6ADC8"
        });
    } else if (effective == QStringLiteral("dracula")) {
        bgColor_ = QColor("#282A36");
        fgColor_ = QColor("#F8F8F2");
        cursorColor_ = QColor("#BD93F9");
        selectionColor_ = QColor(68, 71, 90, 175);
        setAnsi({
            "#21222C", "#FF5555", "#50FA7B", "#F1FA8C",
            "#BD93F9", "#FF79C6", "#8BE9FD", "#F8F8F2",
            "#6272A4", "#FF6E6E", "#69FF94", "#FFFFA5",
            "#D6ACFF", "#FF92DF", "#A4FFFF", "#FFFFFF"
        });
    } else if (effective == QStringLiteral("tokyonight")) {
        bgColor_ = QColor("#1A1B26");
        fgColor_ = QColor("#C0CAF5");
        cursorColor_ = QColor("#7AA2F7");
        selectionColor_ = QColor(51, 70, 124, 150);
        setAnsi({
            "#15161E", "#F7768E", "#9ECE6A", "#E0AF68",
            "#7AA2F7", "#BB9AF7", "#7DCFFF", "#A9B1D6",
            "#414868", "#F7768E", "#9ECE6A", "#E0AF68",
            "#7AA2F7", "#BB9AF7", "#7DCFFF", "#C0CAF5"
        });
    } else if (effective == QStringLiteral("solarized")) {
        bgColor_ = QColor("#002B36");
        fgColor_ = QColor("#93A1A1");
        cursorColor_ = QColor("#268BD2");
        selectionColor_ = QColor(7, 54, 66, 200);
        setAnsi({
            "#073642", "#DC322F", "#859900", "#B58900",
            "#268BD2", "#D33682", "#2AA198", "#EEE8D5",
            "#586E75", "#CB4B16", "#586E75", "#657B83",
            "#839496", "#6C71C4", "#93A1A1", "#FDF6E3"
        });
    } else {
        // MIPO Obsidian Dark (matches MIPO HUB dark theme natively)
        bgColor_ = QColor("#0B1020");
        fgColor_ = QColor("#E6EEFF");
        cursorColor_ = QColor("#6382FF");
        selectionColor_ = QColor(99, 130, 255, 92);
        setAnsi({
            "#1E293B", "#F4687B", "#42C49E", "#F5C469",
            "#6382FF", "#C084FC", "#4FD1E8", "#CBD5EC",
            "#475569", "#FB7185", "#5EEAD4", "#FDE047",
            "#818CF8", "#D8B4FE", "#67E8F9", "#F8FAFC"
        });
    }
    setFillColor(bgColor_);
}

void TerminalCanvas::updateMetrics()
{
    baseFont_ = QFont(fontFamily_);
    baseFont_.setPixelSize(fontSize_);
    baseFont_.setStyleHint(QFont::Monospace);
    baseFont_.setFixedPitch(true);

    QFontMetricsF fm(baseFont_);
    cellW_ = std::max(6.0, fm.horizontalAdvance(QLatin1Char('M')));
    cellH_ = std::max(12.0, std::ceil(fm.height() * 1.18));
    cellAscent_ = fm.ascent() + std::max(0.0, (cellH_ - fm.height()) * 0.5);

    const int newCols = std::max(20, static_cast<int>(std::floor((width() - padX_ * 2.0) / cellW_)));
    const int newRows = std::max(6, static_cast<int>(std::floor((height() - padY_ * 2.0) / cellH_)));
    if (width() > 40.0 && height() > 40.0) {
        resizeGrid(newCols, newRows);
    }
    update();
}

void TerminalCanvas::geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry)
{
    QQuickPaintedItem::geometryChange(newGeometry, oldGeometry);
    if (newGeometry.width() > 40.0 && newGeometry.height() > 40.0) {
        const int newCols = std::clamp(static_cast<int>(std::floor((newGeometry.width() - padX_ * 2.0) / cellW_)), 20, 400);
        const int newRows = std::clamp(static_cast<int>(std::floor((newGeometry.height() - padY_ * 2.0) / cellH_)), 6, 160);
        resizeGrid(newCols, newRows);
    }
}

TerminalCanvas::Cell TerminalCanvas::blankCell() const
{
    Cell c;
    c.fg = curFg_;
    c.bg = curBg_;
    return c;
}

void TerminalCanvas::resetTerminalState(bool clearScrollback)
{
    if (clearScrollback) {
        scrollback_.clear();
        scrollOffset_ = 0;
    }
    usingAltScreen_ = false;
    curCol_ = 0;
    curRow_ = 0;
    curFg_ = 0;
    curBg_ = 0;
    curFlags_ = 0;
    wrapPending_ = false;
    autoWrap_ = true;
    cursorVisible_ = true;
    appCursorKeys_ = false;
    bracketedPaste_ = false;
    parseState_ = ParseState::Normal;
    csiBuf_.clear();
    oscBuf_.clear();
    utf8Codepoint_ = 0;
    utf8Remaining_ = 0;
    scrollTop_ = 0;
    scrollBottom_ = std::max(0, rows_ - 1);

    mainGrid_.resize(rows_);
    altGrid_.resize(rows_);
    for (int r = 0; r < rows_; ++r) {
        mainGrid_[r] = QVector<Cell>(cols_);
        altGrid_[r] = QVector<Cell>(cols_);
    }
    clearSelection();
    emit scrollChanged();
}

void TerminalCanvas::resizeGrid(int newCols, int newRows)
{
    if (newCols == cols_ && newRows == rows_ && mainGrid_.size() == rows_) return;

    auto resizeBuf = [&](QVector<QVector<Cell>> &grid) {
        QVector<QVector<Cell>> resized(newRows);
        for (int r = 0; r < newRows; ++r) {
            resized[r].resize(newCols);
            if (r < grid.size()) {
                const int copyCols = std::min(newCols, static_cast<int>(grid[r].size()));
                for (int c = 0; c < copyCols; ++c) {
                    resized[r][c] = grid[r][c];
                }
            }
        }
        grid.swap(resized);
    };

    // If shrinking vertically on primary screen, push clipped top lines into scrollback
    if (!usingAltScreen_ && newRows < rows_ && curRow_ >= newRows) {
        const int overflow = curRow_ - newRows + 1;
        for (int i = 0; i < overflow && i < mainGrid_.size(); ++i) {
            scrollback_.push_back(mainGrid_[i]);
            if (static_cast<int>(scrollback_.size()) > kMaxScrollback) {
                scrollback_.pop_front();
            }
        }
        if (overflow < mainGrid_.size()) {
            mainGrid_.remove(0, overflow);
        }
        curRow_ = std::max(0, curRow_ - overflow);
    }

    resizeBuf(mainGrid_);
    resizeBuf(altGrid_);
    cols_ = newCols;
    rows_ = newRows;
    scrollTop_ = 0;
    scrollBottom_ = std::max(0, rows_ - 1);
    curCol_ = std::clamp(curCol_, 0, std::max(0, cols_ - 1));
    curRow_ = std::clamp(curRow_, 0, std::max(0, rows_ - 1));
    wrapPending_ = false;
    scrollOffset_ = std::clamp(scrollOffset_, 0, maxScrollOffset());

    emit gridSizeChanged(cols_, rows_);
    emit scrollChanged();
    scheduleRepaint();
}

void TerminalCanvas::clear()
{
    resetTerminalState(true);
    scheduleRepaint();
}

void TerminalCanvas::feedText(const QString &text)
{
    feedBytes(text.toUtf8());
}

void TerminalCanvas::feedBase64(const QString &b64)
{
    const QByteArray raw = QByteArray::fromBase64(b64.toLatin1());
    if (!raw.isEmpty()) feedBytes(raw);
}

void TerminalCanvas::resetAndReplayBase64(const QString &b64)
{
    resetAndReplay(QByteArray::fromBase64(b64.toLatin1()));
}

void TerminalCanvas::resetAndReplay(const QByteArray &bytes)
{
    resetTerminalState(true);
    if (!bytes.isEmpty()) {
        feedBytes(bytes);
    } else {
        scheduleRepaint();
    }
}

void TerminalCanvas::feedBytes(const QByteArray &bytes)
{
    if (bytes.isEmpty()) return;
    const bool wasAtBottom = (scrollOffset_ == 0);
    for (int i = 0; i < bytes.size(); ++i) {
        processByte(static_cast<uint8_t>(bytes.at(i)));
    }
    if (wasAtBottom) {
        scrollOffset_ = 0;
    } else {
        scrollOffset_ = std::clamp(scrollOffset_, 0, maxScrollOffset());
    }
    cursorBlinkOn_ = true;
    emit scrollChanged();
    scheduleRepaint();
}

void TerminalCanvas::processByte(uint8_t b)
{
    switch (parseState_) {
    case ParseState::Normal:
        if (utf8Remaining_ > 0) {
            if ((b & 0xC0) == 0x80) {
                utf8Codepoint_ = (utf8Codepoint_ << 6) | (b & 0x3F);
                --utf8Remaining_;
                if (utf8Remaining_ == 0) {
                    processCodepoint(static_cast<char32_t>(utf8Codepoint_));
                }
                return;
            }
            // Malformed UTF-8 continuation — reset and reprocess byte
            utf8Remaining_ = 0;
            utf8Codepoint_ = 0;
        }
        if (b == 0x1B) {
            parseState_ = ParseState::Esc;
            return;
        }
        if (b < 0x80) {
            processCodepoint(static_cast<char32_t>(b));
        } else if ((b & 0xE0) == 0xC0) {
            utf8Codepoint_ = b & 0x1F;
            utf8Remaining_ = 1;
        } else if ((b & 0xF0) == 0xE0) {
            utf8Codepoint_ = b & 0x0F;
            utf8Remaining_ = 2;
        } else if ((b & 0xF8) == 0xF0) {
            utf8Codepoint_ = b & 0x07;
            utf8Remaining_ = 3;
        }
        break;

    case ParseState::Esc:
        if (b == '[') {
            csiBuf_.clear();
            parseState_ = ParseState::Csi;
        } else if (b == ']') {
            oscBuf_.clear();
            parseState_ = ParseState::Osc;
        } else if (b == 'P') {
            parseState_ = ParseState::Dcs;
        } else if (b == '(' || b == ')' || b == '*' || b == '+') {
            parseState_ = ParseState::EscCharset;
        } else if (b == '7') {
            CursorState &st = usingAltScreen_ ? savedAltCursor_ : savedMainCursor_;
            st = {curCol_, curRow_, curFg_, curBg_, curFlags_, wrapPending_};
            parseState_ = ParseState::Normal;
        } else if (b == '8') {
            const CursorState &st = usingAltScreen_ ? savedAltCursor_ : savedMainCursor_;
            curCol_ = std::clamp(st.col, 0, std::max(0, cols_ - 1));
            curRow_ = std::clamp(st.row, 0, std::max(0, rows_ - 1));
            curFg_ = st.fg;
            curBg_ = st.bg;
            curFlags_ = st.flags;
            wrapPending_ = st.wrapPending;
            parseState_ = ParseState::Normal;
        } else if (b == 'D') {
            lineFeed();
            parseState_ = ParseState::Normal;
        } else if (b == 'M') {
            reverseIndex();
            parseState_ = ParseState::Normal;
        } else if (b == 'E') {
            curCol_ = 0;
            wrapPending_ = false;
            lineFeed();
            parseState_ = ParseState::Normal;
        } else if (b == 'c') {
            resetTerminalState(false);
            parseState_ = ParseState::Normal;
        } else {
            parseState_ = ParseState::Normal;
        }
        break;

    case ParseState::EscCharset:
        parseState_ = ParseState::Normal;
        break;

    case ParseState::Csi:
        if (b >= 0x40 && b <= 0x7E) {
            handleCsi(static_cast<char>(b));
            parseState_ = ParseState::Normal;
        } else if (b == 0x1B) {
            parseState_ = ParseState::Esc;
        } else if (csiBuf_.size() < 256) {
            csiBuf_.append(static_cast<char>(b));
        }
        break;

    case ParseState::Osc:
        if (b == 0x07) {
            handleOsc();
            parseState_ = ParseState::Normal;
        } else if (b == 0x1B) {
            parseState_ = ParseState::OscEsc;
        } else if (oscBuf_.size() < 2048) {
            oscBuf_.append(static_cast<char>(b));
        }
        break;

    case ParseState::OscEsc:
        if (b == '\\') {
            handleOsc();
            parseState_ = ParseState::Normal;
        } else {
            parseState_ = ParseState::Normal;
        }
        break;

    case ParseState::Dcs:
        if (b == 0x1B) parseState_ = ParseState::DcsEsc;
        break;

    case ParseState::DcsEsc:
        parseState_ = ParseState::Normal;
        break;
    }
}

bool TerminalCanvas::isWideCodepoint(char32_t cp)
{
    return (cp >= 0x1100 && cp <= 0x115F)
        || (cp >= 0x2E80 && cp <= 0x303E)
        || (cp >= 0x3041 && cp <= 0x33FF)
        || (cp >= 0x3400 && cp <= 0x4DBF)
        || (cp >= 0x4E00 && cp <= 0xA4CF)
        || (cp >= 0xAC00 && cp <= 0xD7A3)
        || (cp >= 0xF900 && cp <= 0xFAFF)
        || (cp >= 0xFE10 && cp <= 0xFE6F)
        || (cp >= 0xFF01 && cp <= 0xFF60)
        || (cp >= 0xFFE0 && cp <= 0xFFE6)
        || (cp >= 0x1F300 && cp <= 0x1FAFF)
        || (cp >= 0x20000 && cp <= 0x3FFFF);
}

void TerminalCanvas::processCodepoint(char32_t cp)
{
    switch (cp) {
    case 0x07:
        emit bellTriggered();
        return;
    case 0x08: // BS
        wrapPending_ = false;
        if (curCol_ > 0) --curCol_;
        return;
    case 0x09: { // TAB
        wrapPending_ = false;
        const int nextStop = std::min(cols_ - 1, ((curCol_ / 8) + 1) * 8);
        curCol_ = nextStop;
        return;
    }
    case 0x0A: // LF
    case 0x0B: // VT
    case 0x0C: // FF
        lineFeed();
        return;
    case 0x0D: // CR
        curCol_ = 0;
        wrapPending_ = false;
        return;
    default:
        break;
    }
    if (cp < 0x20 || cp == 0x7F) return;

    const QString text = QString::fromUcs4(&cp, 1);
    putChar(text, isWideCodepoint(cp));
}

void TerminalCanvas::putChar(const QString &ch, bool isWide)
{
    QVector<QVector<Cell>> &grid = usingAltScreen_ ? altGrid_ : mainGrid_;
    if (grid.isEmpty() || cols_ <= 0) return;

    if (wrapPending_) {
        if (autoWrap_) {
            curCol_ = 0;
            lineFeed();
        }
        wrapPending_ = false;
    }
    if (isWide && curCol_ >= cols_ - 1 && cols_ >= 2) {
        if (autoWrap_) {
            grid[curRow_][curCol_] = blankCell();
            curCol_ = 0;
            lineFeed();
        }
    }

    QVector<Cell> &row = grid[curRow_];
    // Clean up broken wide character if overwriting its second half
    if (curCol_ > 0 && (row[curCol_].flags & FlagWideCont)) {
        row[curCol_ - 1] = blankCell();
    }
    if ((row[curCol_].flags & FlagWide) && curCol_ + 1 < cols_) {
        row[curCol_ + 1] = blankCell();
    }

    Cell c;
    c.ch = ch;
    c.fg = curFg_;
    c.bg = curBg_;
    c.flags = curFlags_ | (isWide ? FlagWide : 0);
    row[curCol_] = c;

    if (isWide && curCol_ + 1 < cols_) {
        Cell cont;
        cont.fg = curFg_;
        cont.bg = curBg_;
        cont.flags = curFlags_ | FlagWideCont;
        row[curCol_ + 1] = cont;
        if (curCol_ + 2 >= cols_) {
            curCol_ = cols_ - 1;
            wrapPending_ = true;
        } else {
            curCol_ += 2;
        }
    } else {
        if (curCol_ + 1 >= cols_) {
            wrapPending_ = true;
        } else {
            ++curCol_;
        }
    }
}

void TerminalCanvas::lineFeed()
{
    wrapPending_ = false;
    if (curRow_ == scrollBottom_) {
        scrollUpRegion(scrollTop_, scrollBottom_, 1, !usingAltScreen_ && scrollTop_ == 0 && scrollBottom_ == rows_ - 1);
    } else if (curRow_ < rows_ - 1) {
        ++curRow_;
    }
}

void TerminalCanvas::reverseIndex()
{
    wrapPending_ = false;
    if (curRow_ == scrollTop_) {
        scrollDownRegion(scrollTop_, scrollBottom_, 1);
    } else if (curRow_ > 0) {
        --curRow_;
    }
}

void TerminalCanvas::scrollUpRegion(int top, int bottom, int count, bool saveToScrollback)
{
    QVector<QVector<Cell>> &grid = usingAltScreen_ ? altGrid_ : mainGrid_;
    if (top < 0 || bottom >= rows_ || top > bottom || count <= 0) return;
    count = std::min(count, bottom - top + 1);
    if (saveToScrollback) {
        for (int i = 0; i < count; ++i) {
            scrollback_.push_back(grid[top + i]);
            if (static_cast<int>(scrollback_.size()) > kMaxScrollback) {
                scrollback_.pop_front();
            }
        }
    }
    for (int r = top; r <= bottom - count; ++r) {
        grid[r] = std::move(grid[r + count]);
    }
    for (int r = bottom - count + 1; r <= bottom; ++r) {
        grid[r] = QVector<Cell>(cols_, blankCell());
    }
}

void TerminalCanvas::scrollDownRegion(int top, int bottom, int count)
{
    QVector<QVector<Cell>> &grid = usingAltScreen_ ? altGrid_ : mainGrid_;
    if (top < 0 || bottom >= rows_ || top > bottom || count <= 0) return;
    count = std::min(count, bottom - top + 1);
    for (int r = bottom; r >= top + count; --r) {
        grid[r] = std::move(grid[r - count]);
    }
    for (int r = top; r < top + count; ++r) {
        grid[r] = QVector<Cell>(cols_, blankCell());
    }
}

void TerminalCanvas::clearRow(QVector<Cell> &line, int fromCol, int toCol)
{
    const int s = std::clamp(fromCol, 0, cols_);
    const int e = std::clamp(toCol, 0, cols_);
    const Cell blank = blankCell();
    for (int c = s; c < e; ++c) {
        line[c] = blank;
    }
}

void TerminalCanvas::switchScreen(bool alt)
{
    if (usingAltScreen_ == alt) return;
    if (alt) {
        savedMainCursor_ = {curCol_, curRow_, curFg_, curBg_, curFlags_, wrapPending_};
        usingAltScreen_ = true;
        for (int r = 0; r < rows_; ++r) {
            altGrid_[r] = QVector<Cell>(cols_);
        }
        curCol_ = 0;
        curRow_ = 0;
        wrapPending_ = false;
        scrollTop_ = 0;
        scrollBottom_ = std::max(0, rows_ - 1);
        scrollOffset_ = 0;
    } else {
        usingAltScreen_ = false;
        curCol_ = std::clamp(savedMainCursor_.col, 0, std::max(0, cols_ - 1));
        curRow_ = std::clamp(savedMainCursor_.row, 0, std::max(0, rows_ - 1));
        curFg_ = savedMainCursor_.fg;
        curBg_ = savedMainCursor_.bg;
        curFlags_ = savedMainCursor_.flags;
        wrapPending_ = savedMainCursor_.wrapPending;
        scrollTop_ = 0;
        scrollBottom_ = std::max(0, rows_ - 1);
    }
    clearSelection();
    emit scrollChanged();
}

void TerminalCanvas::handleCsi(char finalByte)
{
    QByteArray raw = csiBuf_;
    bool decPrivate = false;
    if (raw.startsWith('?')) {
        decPrivate = true;
        raw.remove(0, 1);
    } else if (raw.startsWith('>') || raw.startsWith('!') || raw.startsWith('=')) {
        // Ignore secondary DA / private modifiers
        return;
    }

    QVector<int> params;
    if (!raw.isEmpty()) {
        const QList<QByteArray> parts = raw.split(';');
        for (const QByteArray &part : parts) {
            bool ok = false;
            const int v = part.toInt(&ok);
            params.append(ok ? v : 0);
        }
    }
    auto p = [&](int idx, int defVal) -> int {
        if (idx >= params.size() || params[idx] <= 0) return defVal;
        return params[idx];
    };

    if (decPrivate) {
        if (finalByte == 'h') handleDecPrivateMode(params, true);
        else if (finalByte == 'l') handleDecPrivateMode(params, false);
        return;
    }

    QVector<QVector<Cell>> &grid = usingAltScreen_ ? altGrid_ : mainGrid_;
    switch (finalByte) {
    case 'A': // CUU
        wrapPending_ = false;
        curRow_ = std::max(scrollTop_, curRow_ - p(0, 1));
        break;
    case 'B': // CUD
        wrapPending_ = false;
        curRow_ = std::min(scrollBottom_, curRow_ + p(0, 1));
        break;
    case 'C': // CUF
        wrapPending_ = false;
        curCol_ = std::min(cols_ - 1, curCol_ + p(0, 1));
        break;
    case 'D': // CUB
        wrapPending_ = false;
        curCol_ = std::max(0, curCol_ - p(0, 1));
        break;
    case 'E': // CNL
        wrapPending_ = false;
        curCol_ = 0;
        curRow_ = std::min(rows_ - 1, curRow_ + p(0, 1));
        break;
    case 'F': // CPL
        wrapPending_ = false;
        curCol_ = 0;
        curRow_ = std::max(0, curRow_ - p(0, 1));
        break;
    case 'G': // CHA
        wrapPending_ = false;
        curCol_ = std::clamp(p(0, 1) - 1, 0, cols_ - 1);
        break;
    case 'd': // VPA
        wrapPending_ = false;
        curRow_ = std::clamp(p(0, 1) - 1, 0, rows_ - 1);
        break;
    case 'H':
    case 'f':
        wrapPending_ = false;
        curRow_ = std::clamp(p(0, 1) - 1, 0, rows_ - 1);
        curCol_ = std::clamp(p(1, 1) - 1, 0, cols_ - 1);
        break;
    case 'J': { // ED
        const int mode = params.isEmpty() ? 0 : params[0];
        if (mode == 0) {
            clearRow(grid[curRow_], curCol_, cols_);
            for (int r = curRow_ + 1; r < rows_; ++r) clearRow(grid[r], 0, cols_);
        } else if (mode == 1) {
            for (int r = 0; r < curRow_; ++r) clearRow(grid[r], 0, cols_);
            clearRow(grid[curRow_], 0, curCol_ + 1);
        } else if (mode == 2 || mode == 3) {
            for (int r = 0; r < rows_; ++r) clearRow(grid[r], 0, cols_);
            if (mode == 3 && !usingAltScreen_) {
                scrollback_.clear();
                scrollOffset_ = 0;
            }
        }
        break;
    }
    case 'K': { // EL
        const int mode = params.isEmpty() ? 0 : params[0];
        if (mode == 0) clearRow(grid[curRow_], curCol_, cols_);
        else if (mode == 1) clearRow(grid[curRow_], 0, curCol_ + 1);
        else if (mode == 2) clearRow(grid[curRow_], 0, cols_);
        break;
    }
    case 'X': { // ECH
        const int n = p(0, 1);
        clearRow(grid[curRow_], curCol_, std::min(cols_, curCol_ + n));
        break;
    }
    case 'L': // IL
        if (curRow_ >= scrollTop_ && curRow_ <= scrollBottom_) {
            scrollDownRegion(curRow_, scrollBottom_, p(0, 1));
        }
        break;
    case 'M': // DL
        if (curRow_ >= scrollTop_ && curRow_ <= scrollBottom_) {
            scrollUpRegion(curRow_, scrollBottom_, p(0, 1), false);
        }
        break;
    case 'P': { // DCH
        const int n = std::min(cols_ - curCol_, p(0, 1));
        QVector<Cell> &row = grid[curRow_];
        for (int c = curCol_; c < cols_ - n; ++c) row[c] = row[c + n];
        clearRow(row, cols_ - n, cols_);
        break;
    }
    case '@': { // ICH
        const int n = std::min(cols_ - curCol_, p(0, 1));
        QVector<Cell> &row = grid[curRow_];
        for (int c = cols_ - 1; c >= curCol_ + n; --c) row[c] = row[c - n];
        clearRow(row, curCol_, curCol_ + n);
        break;
    }
    case 'S': // SU
        scrollUpRegion(scrollTop_, scrollBottom_, p(0, 1), false);
        break;
    case 'T': // SD
        scrollDownRegion(scrollTop_, scrollBottom_, p(0, 1));
        break;
    case 'r': { // DECSTBM
        const int top = std::clamp(p(0, 1) - 1, 0, rows_ - 1);
        const int bottom = std::clamp(p(1, rows_) - 1, 0, rows_ - 1);
        if (top < bottom) {
            scrollTop_ = top;
            scrollBottom_ = bottom;
        } else {
            scrollTop_ = 0;
            scrollBottom_ = rows_ - 1;
        }
        curCol_ = 0;
        curRow_ = 0;
        wrapPending_ = false;
        break;
    }
    case 's': {
        CursorState &st = usingAltScreen_ ? savedAltCursor_ : savedMainCursor_;
        st = {curCol_, curRow_, curFg_, curBg_, curFlags_, wrapPending_};
        break;
    }
    case 'u': {
        const CursorState &st = usingAltScreen_ ? savedAltCursor_ : savedMainCursor_;
        curCol_ = std::clamp(st.col, 0, std::max(0, cols_ - 1));
        curRow_ = std::clamp(st.row, 0, std::max(0, rows_ - 1));
        curFg_ = st.fg;
        curBg_ = st.bg;
        curFlags_ = st.flags;
        wrapPending_ = st.wrapPending;
        break;
    }
    case 'm':
        handleSgr(params);
        break;
    case 'n': // DSR
        if (!params.isEmpty() && params[0] == 6) {
            const QByteArray reply = QStringLiteral("\x1b[%1;%2R").arg(curRow_ + 1).arg(curCol_ + 1).toLatin1();
            emitUserBytes(reply);
        }
        break;
    default:
        break;
    }
}

void TerminalCanvas::handleSgr(const QVector<int> &params)
{
    if (params.isEmpty()) {
        curFg_ = 0;
        curBg_ = 0;
        curFlags_ = 0;
        return;
    }
    for (int i = 0; i < params.size(); ++i) {
        const int code = params[i];
        if (code == 0) {
            curFg_ = 0;
            curBg_ = 0;
            curFlags_ = 0;
        } else if (code == 1) {
            curFlags_ |= FlagBold;
        } else if (code == 2) {
            curFlags_ |= FlagDim;
        } else if (code == 3) {
            curFlags_ |= FlagItalic;
        } else if (code == 4) {
            curFlags_ |= FlagUnderline;
        } else if (code == 7) {
            curFlags_ |= FlagInverse;
        } else if (code == 22) {
            curFlags_ &= ~(FlagBold | FlagDim);
        } else if (code == 23) {
            curFlags_ &= ~FlagItalic;
        } else if (code == 24) {
            curFlags_ &= ~FlagUnderline;
        } else if (code == 27) {
            curFlags_ &= ~FlagInverse;
        } else if (code >= 30 && code <= 37) {
            curFg_ = static_cast<uint32_t>(code - 30 + 1);
        } else if (code == 39) {
            curFg_ = 0;
        } else if (code >= 40 && code <= 47) {
            curBg_ = static_cast<uint32_t>(code - 40 + 1);
        } else if (code == 49) {
            curBg_ = 0;
        } else if (code >= 90 && code <= 97) {
            curFg_ = static_cast<uint32_t>(code - 90 + 8 + 1);
        } else if (code >= 100 && code <= 107) {
            curBg_ = static_cast<uint32_t>(code - 100 + 8 + 1);
        } else if ((code == 38 || code == 48) && i + 1 < params.size()) {
            const bool isFg = (code == 38);
            const int mode = params[i + 1];
            if (mode == 5 && i + 2 < params.size()) {
                const uint32_t encoded = static_cast<uint32_t>(std::clamp(params[i + 2], 0, 255) + 1);
                if (isFg) curFg_ = encoded;
                else curBg_ = encoded;
                i += 2;
            } else if (mode == 2 && i + 4 < params.size()) {
                const uint32_t r = static_cast<uint32_t>(std::clamp(params[i + 2], 0, 255));
                const uint32_t g = static_cast<uint32_t>(std::clamp(params[i + 3], 0, 255));
                const uint32_t b = static_cast<uint32_t>(std::clamp(params[i + 4], 0, 255));
                const uint32_t encoded = 0x01000000u | (r << 16) | (g << 8) | b;
                if (isFg) curFg_ = encoded;
                else curBg_ = encoded;
                i += 4;
            }
        }
    }
}

void TerminalCanvas::handleDecPrivateMode(const QVector<int> &params, bool enable)
{
    for (int mode : params) {
        switch (mode) {
        case 1:
            appCursorKeys_ = enable;
            break;
        case 7:
            autoWrap_ = enable;
            break;
        case 25:
            cursorVisible_ = enable;
            break;
        case 47:
        case 1047:
        case 1049:
            switchScreen(enable);
            break;
        case 2004:
            bracketedPaste_ = enable;
            break;
        default:
            break;
        }
    }
}

void TerminalCanvas::handleOsc()
{
    const int sep = oscBuf_.indexOf(';');
    if (sep <= 0) return;
    const QByteArray code = oscBuf_.left(sep);
    if (code == "0" || code == "2") {
        const QString title = QString::fromUtf8(oscBuf_.mid(sep + 1));
        if (terminalTitle_ != title) {
            terminalTitle_ = title;
            emit terminalTitleChanged();
        }
    }
}

QColor TerminalCanvas::xterm256Color(int idx, const QColor ansi16[16])
{
    if (idx < 16) return ansi16[std::clamp(idx, 0, 15)];
    if (idx < 232) {
        const int v = idx - 16;
        const int r = (v / 36) % 6;
        const int g = (v / 6) % 6;
        const int b = v % 6;
        static constexpr int levels[6] = {0, 95, 135, 175, 215, 255};
        return QColor(levels[r], levels[g], levels[b]);
    }
    const int gray = 8 + (idx - 232) * 10;
    return QColor(gray, gray, gray);
}

QColor TerminalCanvas::resolveColor(uint32_t encoded, bool isFg, bool bold) const
{
    if (encoded == 0) return isFg ? fgColor_ : bgColor_;
    if (encoded & 0x01000000u) {
        return QColor((encoded >> 16) & 0xFF, (encoded >> 8) & 0xFF, encoded & 0xFF);
    }
    int idx = static_cast<int>(encoded - 1);
    if (isFg && bold && idx < 8) idx += 8;
    return xterm256Color(idx, ansiColors_);
}

int TerminalCanvas::totalVirtualRows() const
{
    return (usingAltScreen_ ? 0 : static_cast<int>(scrollback_.size())) + rows_;
}

const QVector<TerminalCanvas::Cell> *TerminalCanvas::lineAtVirtualRow(int virtualRow) const
{
    if (usingAltScreen_) {
        if (virtualRow < 0 || virtualRow >= altGrid_.size()) return nullptr;
        return &altGrid_[virtualRow];
    }
    const int sbSize = static_cast<int>(scrollback_.size());
    if (virtualRow < 0) return nullptr;
    if (virtualRow < sbSize) return &scrollback_[static_cast<size_t>(virtualRow)];
    const int gridRow = virtualRow - sbSize;
    if (gridRow >= 0 && gridRow < mainGrid_.size()) return &mainGrid_[gridRow];
    return nullptr;
}

void TerminalCanvas::normalizedSelection(int &sr, int &sc, int &er, int &ec) const
{
    if (selAnchorRow_ < selEndRow_ || (selAnchorRow_ == selEndRow_ && selAnchorCol_ <= selEndCol_)) {
        sr = selAnchorRow_;
        sc = selAnchorCol_;
        er = selEndRow_;
        ec = selEndCol_;
    } else {
        sr = selEndRow_;
        sc = selEndCol_;
        er = selAnchorRow_;
        ec = selAnchorCol_;
    }
}

void TerminalCanvas::paint(QPainter *painter)
{
    painter->fillRect(boundingRect(), bgColor_);

    const int sbSize = usingAltScreen_ ? 0 : static_cast<int>(scrollback_.size());
    const int topVirtualRow = std::max(0, sbSize - scrollOffset_);

    int selSR = 0, selSC = 0, selER = 0, selEC = 0;
    const bool drawSel = hasSelection();
    if (drawSel) normalizedSelection(selSR, selSC, selER, selEC);

    QFont boldFont = baseFont_;
    boldFont.setBold(true);
    QFont italicFont = baseFont_;
    italicFont.setItalic(true);

    for (int r = 0; r < rows_; ++r) {
        const int vRow = topVirtualRow + r;
        const QVector<Cell> *line = lineAtVirtualRow(vRow);
        if (!line) continue;

        const qreal y = padY_ + r * cellH_;
        const int lineCols = std::min(cols_, static_cast<int>(line->size()));

        for (int c = 0; c < lineCols; ++c) {
            const Cell &cell = line->at(c);
            if (cell.flags & FlagWideCont) continue;

            const bool isWide = (cell.flags & FlagWide) != 0;
            const int span = isWide ? 2 : 1;
            const qreal x = padX_ + c * cellW_;
            const qreal w = cellW_ * span;

            bool isSelected = false;
            if (drawSel && vRow >= selSR && vRow <= selER) {
                if (vRow == selSR && vRow == selER) isSelected = (c >= selSC && c < selEC);
                else if (vRow == selSR) isSelected = (c >= selSC);
                else if (vRow == selER) isSelected = (c < selEC);
                else isSelected = true;
            }

            const bool inverse = (cell.flags & FlagInverse) != 0;
            QColor fg = resolveColor(inverse ? cell.bg : cell.fg, !inverse, (cell.flags & FlagBold) != 0);
            QColor bg = resolveColor(inverse ? cell.fg : cell.bg, inverse, false);
            if (cell.flags & FlagDim) fg.setAlpha(155);

            if (bg != bgColor_) {
                painter->fillRect(QRectF(x, y, w + 0.5, cellH_ + 0.5), bg);
            }
            if (isSelected) {
                painter->fillRect(QRectF(x, y, w + 0.5, cellH_ + 0.5), selectionColor_);
            }

            if (!cell.ch.isEmpty() && cell.ch != QLatin1String(" ")) {
                if (cell.flags & FlagBold) painter->setFont(boldFont);
                else if (cell.flags & FlagItalic) painter->setFont(italicFont);
                else painter->setFont(baseFont_);

                painter->setPen(fg);
                painter->drawText(QPointF(x, y + cellAscent_), cell.ch);
            }

            if (cell.flags & FlagUnderline) {
                painter->fillRect(QRectF(x, y + cellAscent_ + 2.0, w, 1.0), fg);
            }
        }
    }

    // Draw cursor when viewing live bottom
    if (scrollOffset_ == 0 && cursorVisible_ && curRow_ >= 0 && curRow_ < rows_ && curCol_ >= 0 && curCol_ < cols_) {
        const qreal cx = padX_ + curCol_ * cellW_;
        const qreal cy = padY_ + curRow_ * cellH_;
        if (hasActiveFocus()) {
            if (cursorBlinkOn_) {
                painter->fillRect(QRectF(cx, cy + 1.0, std::max(2.0, cellW_), cellH_ - 2.0), cursorColor_);
                const QVector<Cell> &gridRow = (usingAltScreen_ ? altGrid_ : mainGrid_)[curRow_];
                if (curCol_ < gridRow.size() && !gridRow[curCol_].ch.isEmpty()) {
                    painter->setFont(baseFont_);
                    painter->setPen(bgColor_);
                    painter->drawText(QPointF(cx, cy + cellAscent_), gridRow[curCol_].ch);
                }
            }
        } else {
            painter->setPen(cursorColor_);
            painter->drawRect(QRectF(cx + 0.5, cy + 1.5, std::max(2.0, cellW_) - 1.0, cellH_ - 3.0));
        }
    }

    // Draw IME preedit string overlay at cursor if composing CJK input
    if (!preeditString_.isEmpty() && scrollOffset_ == 0) {
        const qreal cx = padX_ + curCol_ * cellW_;
        const qreal cy = padY_ + curRow_ * cellH_;
        QFontMetricsF fm(baseFont_);
        const qreal pw = fm.horizontalAdvance(preeditString_) + 6.0;
        painter->fillRect(QRectF(cx, cy, pw, cellH_), cursorColor_);
        painter->setFont(baseFont_);
        painter->setPen(bgColor_);
        painter->drawText(QPointF(cx + 3.0, cy + cellAscent_), preeditString_);
    }

    // Subtle scrollback indicator bar on the right edge
    if (!usingAltScreen_ && !scrollback_.empty()) {
        const qreal totalLines = static_cast<qreal>(scrollback_.size() + rows_);
        const qreal trackH = std::max(20.0, height() - 12.0);
        const qreal thumbH = std::clamp(trackH * (static_cast<qreal>(rows_) / totalLines), 24.0, trackH);
        const qreal ratio = 1.0 - (static_cast<qreal>(scrollOffset_) / std::max(1.0, static_cast<qreal>(scrollback_.size())));
        const qreal thumbY = 6.0 + ratio * (trackH - thumbH);
        QColor barColor = fgColor_;
        barColor.setAlpha(scrollOffset_ > 0 ? 115 : 42);
        painter->setPen(Qt::NoPen);
        painter->setBrush(barColor);
        painter->drawRoundedRect(QRectF(width() - 7.0, thumbY, 4.0, thumbH), 2.0, 2.0);
    }
}

void TerminalCanvas::emitUserBytes(const QByteArray &data)
{
    if (data.isEmpty()) return;
    if (scrollOffset_ > 0) scrollToBottom();
    cursorBlinkOn_ = true;
    emit inputBytes(data);
    emit inputBase64(QString::fromLatin1(data.toBase64()));
    emit inputText(QString::fromUtf8(data));
}

void TerminalCanvas::scheduleRepaint()
{
    if (!repaintPending_) {
        repaintPending_ = true;
        repaintTimer_->start();
    }
}

void TerminalCanvas::scrollLines(int delta)
{
    if (usingAltScreen_) return;
    const int next = std::clamp(scrollOffset_ + delta, 0, maxScrollOffset());
    if (next != scrollOffset_) {
        scrollOffset_ = next;
        emit scrollChanged();
        update();
    }
}

void TerminalCanvas::scrollToBottom()
{
    if (scrollOffset_ != 0) {
        scrollOffset_ = 0;
        emit scrollChanged();
        update();
    }
}

QString TerminalCanvas::selectedText() const
{
    if (!hasSelection()) return {};
    int sr, sc, er, ec;
    normalizedSelection(sr, sc, er, ec);

    QStringList lines;
    for (int r = sr; r <= er; ++r) {
        const QVector<Cell> *line = lineAtVirtualRow(r);
        if (!line) continue;
        const int fromC = (r == sr) ? std::max(0, sc) : 0;
        const int toC = (r == er) ? std::min(static_cast<int>(line->size()), ec) : static_cast<int>(line->size());
        QString rowText;
        for (int c = fromC; c < toC; ++c) {
            const Cell &cell = line->at(c);
            if (cell.flags & FlagWideCont) continue;
            rowText += cell.ch.isEmpty() ? QStringLiteral(" ") : cell.ch;
        }
        while (rowText.endsWith(QLatin1Char(' '))) rowText.chop(1);
        lines.append(rowText);
    }
    return lines.join(QLatin1Char('\n'));
}

void TerminalCanvas::copySelection()
{
    const QString text = selectedText();
    if (!text.isEmpty() && QGuiApplication::clipboard()) {
        QGuiApplication::clipboard()->setText(text);
    }
}

void TerminalCanvas::pasteClipboard()
{
    if (!QGuiApplication::clipboard()) return;
    QString text = QGuiApplication::clipboard()->text();
    if (text.isEmpty()) return;
    text.replace(QStringLiteral("\r\n"), QStringLiteral("\r"));
    text.replace(QLatin1Char('\n'), QLatin1Char('\r'));
    QByteArray bytes = text.toUtf8();
    if (bracketedPaste_) {
        bytes.prepend("\x1b[200~");
        bytes.append("\x1b[201~");
    }
    emitUserBytes(bytes);
}

void TerminalCanvas::selectAll()
{
    selAnchorRow_ = 0;
    selAnchorCol_ = 0;
    selEndRow_ = std::max(0, totalVirtualRows() - 1);
    selEndCol_ = cols_;
    selectionActive_ = true;
    emit selectionChanged();
    update();
}

void TerminalCanvas::clearSelection()
{
    if (!selectionActive_) return;
    selectionActive_ = false;
    selecting_ = false;
    emit selectionChanged();
    update();
}

void TerminalCanvas::sendSpecialKey(const QString &name)
{
    const QString k = name.trimmed().toLower();
    if (k == QStringLiteral("ctrl+c")) emitUserBytes(QByteArray("\x03", 1));
    else if (k == QStringLiteral("ctrl+d")) emitUserBytes(QByteArray("\x04", 1));
    else if (k == QStringLiteral("ctrl+l")) emitUserBytes(QByteArray("\x0c", 1));
    else if (k == QStringLiteral("ctrl+z")) emitUserBytes(QByteArray("\x1a", 1));
    else if (k == QStringLiteral("esc")) emitUserBytes(QByteArray("\x1b", 1));
    else if (k == QStringLiteral("tab")) emitUserBytes(QByteArray("\t", 1));
    else if (k == QStringLiteral("enter")) emitUserBytes(QByteArray("\r", 1));
}

void TerminalCanvas::keyPressEvent(QKeyEvent *event)
{
    const Qt::KeyboardModifiers mods = event->modifiers();
    const int key = event->key();

#ifdef Q_OS_MACOS
    const bool copyShortcut = (mods & Qt::ControlModifier) && key == Qt::Key_C;
    const bool pasteShortcut = (mods & Qt::ControlModifier) && key == Qt::Key_V;
    const bool selectAllShortcut = (mods & Qt::ControlModifier) && key == Qt::Key_A;
    const bool ctrlHeld = (mods & Qt::MetaModifier) != 0;
#else
    const bool copyShortcut = (mods & Qt::ControlModifier) && (mods & Qt::ShiftModifier) && key == Qt::Key_C;
    const bool pasteShortcut = (mods & Qt::ControlModifier) && (mods & Qt::ShiftModifier) && key == Qt::Key_V;
    const bool selectAllShortcut = (mods & Qt::ControlModifier) && (mods & Qt::ShiftModifier) && key == Qt::Key_A;
    const bool ctrlHeld = (mods & Qt::ControlModifier) != 0;
#endif

    if (copyShortcut && hasSelection()) {
        copySelection();
        event->accept();
        return;
    }
    if (pasteShortcut) {
        pasteClipboard();
        event->accept();
        return;
    }
    if (selectAllShortcut) {
        selectAll();
        event->accept();
        return;
    }

    // Shift+PageUp / Shift+PageDown for scrollback
    if ((mods & Qt::ShiftModifier) && key == Qt::Key_PageUp) {
        scrollLines(std::max(1, rows_ - 2));
        event->accept();
        return;
    }
    if ((mods & Qt::ShiftModifier) && key == Qt::Key_PageDown) {
        scrollLines(-std::max(1, rows_ - 2));
        event->accept();
        return;
    }

    QByteArray seq;
    if (ctrlHeld && key >= Qt::Key_A && key <= Qt::Key_Z) {
        seq.append(static_cast<char>(key - Qt::Key_A + 1));
    } else if (ctrlHeld && key == Qt::Key_BracketLeft) {
        seq.append('\x1b');
    } else if (ctrlHeld && key == Qt::Key_Backslash) {
        seq.append('\x1c');
    } else if (ctrlHeld && key == Qt::Key_BracketRight) {
        seq.append('\x1d');
    } else {
        switch (key) {
        case Qt::Key_Return:
        case Qt::Key_Enter:
            seq = "\r";
            break;
        case Qt::Key_Backspace:
            seq = (mods & Qt::AltModifier) ? "\x1b\x7f" : "\x7f";
            break;
        case Qt::Key_Tab:
            seq = "\t";
            break;
        case Qt::Key_Backtab:
            seq = "\x1b[Z";
            break;
        case Qt::Key_Escape:
            seq = "\x1b";
            break;
        case Qt::Key_Up:
            seq = appCursorKeys_ ? "\x1bOA" : "\x1b[A";
            break;
        case Qt::Key_Down:
            seq = appCursorKeys_ ? "\x1bOB" : "\x1b[B";
            break;
        case Qt::Key_Right:
            seq = appCursorKeys_ ? "\x1bOC" : "\x1b[C";
            break;
        case Qt::Key_Left:
            seq = appCursorKeys_ ? "\x1bOD" : "\x1b[D";
            break;
        case Qt::Key_Home:
            seq = appCursorKeys_ ? "\x1bOH" : "\x1b[H";
            break;
        case Qt::Key_End:
            seq = appCursorKeys_ ? "\x1bOF" : "\x1b[F";
            break;
        case Qt::Key_Insert:
            seq = "\x1b[2~";
            break;
        case Qt::Key_Delete:
            seq = "\x1b[3~";
            break;
        case Qt::Key_PageUp:
            seq = "\x1b[5~";
            break;
        case Qt::Key_PageDown:
            seq = "\x1b[6~";
            break;
        case Qt::Key_F1:  seq = "\x1bOP"; break;
        case Qt::Key_F2:  seq = "\x1bOQ"; break;
        case Qt::Key_F3:  seq = "\x1bOR"; break;
        case Qt::Key_F4:  seq = "\x1bOS"; break;
        case Qt::Key_F5:  seq = "\x1b[15~"; break;
        case Qt::Key_F6:  seq = "\x1b[17~"; break;
        case Qt::Key_F7:  seq = "\x1b[18~"; break;
        case Qt::Key_F8:  seq = "\x1b[19~"; break;
        case Qt::Key_F9:  seq = "\x1b[20~"; break;
        case Qt::Key_F10: seq = "\x1b[21~"; break;
        case Qt::Key_F11: seq = "\x1b[23~"; break;
        case Qt::Key_F12: seq = "\x1b[24~"; break;
        default: {
            const QString txt = event->text();
            if (!txt.isEmpty()) {
                if (mods & Qt::AltModifier) seq.append('\x1b');
                seq.append(txt.toUtf8());
            }
            break;
        }
        }
    }

    if (!seq.isEmpty()) {
        clearSelection();
        emitUserBytes(seq);
        event->accept();
        return;
    }
    QQuickPaintedItem::keyPressEvent(event);
}

void TerminalCanvas::inputMethodEvent(QInputMethodEvent *event)
{
    preeditString_ = event->preeditString();
    const QString commit = event->commitString();
    if (!commit.isEmpty()) {
        clearSelection();
        emitUserBytes(commit.toUtf8());
    }
    update();
    event->accept();
}

QVariant TerminalCanvas::inputMethodQuery(Qt::InputMethodQuery query) const
{
    if (query == Qt::ImCursorRectangle) {
        return QRectF(padX_ + curCol_ * cellW_, padY_ + curRow_ * cellH_, cellW_, cellH_);
    }
    if (query == Qt::ImFont) {
        return baseFont_;
    }
    return QQuickPaintedItem::inputMethodQuery(query);
}

QPair<int, int> TerminalCanvas::pointToGridPos(const QPointF &pt) const
{
    const int sbSize = usingAltScreen_ ? 0 : static_cast<int>(scrollback_.size());
    const int topVirtualRow = std::max(0, sbSize - scrollOffset_);
    const int localRow = std::clamp(static_cast<int>(std::floor((pt.y() - padY_) / cellH_)), 0, rows_ - 1);
    const int col = std::clamp(static_cast<int>(std::floor((pt.x() - padX_) / cellW_)), 0, cols_);
    return {topVirtualRow + localRow, col};
}

void TerminalCanvas::mousePressEvent(QMouseEvent *event)
{
    forceActiveFocus();
    if (event->button() == Qt::RightButton) {
        if (hasSelection()) copySelection();
        else pasteClipboard();
        event->accept();
        return;
    }
    if (event->button() == Qt::LeftButton) {
        const auto pos = pointToGridPos(event->position());
        selAnchorRow_ = selEndRow_ = pos.first;
        selAnchorCol_ = selEndCol_ = pos.second;
        selecting_ = true;
        selectionActive_ = true;
        emit selectionChanged();
        update();
        event->accept();
        return;
    }
    QQuickPaintedItem::mousePressEvent(event);
}

void TerminalCanvas::mouseMoveEvent(QMouseEvent *event)
{
    if (selecting_) {
        const auto pos = pointToGridPos(event->position());
        if (pos.first != selEndRow_ || pos.second != selEndCol_) {
            selEndRow_ = pos.first;
            selEndCol_ = pos.second;
            emit selectionChanged();
            update();
        }
        event->accept();
        return;
    }
    QQuickPaintedItem::mouseMoveEvent(event);
}

void TerminalCanvas::mouseReleaseEvent(QMouseEvent *event)
{
    if (event->button() == Qt::LeftButton && selecting_) {
        selecting_ = false;
        if (!hasSelection()) {
            selectionActive_ = false;
            emit selectionChanged();
        }
        update();
        event->accept();
        return;
    }
    QQuickPaintedItem::mouseReleaseEvent(event);
}

void TerminalCanvas::mouseDoubleClickEvent(QMouseEvent *event)
{
    if (event->button() == Qt::LeftButton) {
        const auto pos = pointToGridPos(event->position());
        const QVector<Cell> *line = lineAtVirtualRow(pos.first);
        if (line && pos.second < line->size()) {
            auto isWordChar = [](const QString &s) {
                if (s.isEmpty() || s == QLatin1String(" ")) return false;
                const QChar ch = s.at(0);
                return ch.isLetterOrNumber() || ch == QLatin1Char('_') || ch == QLatin1Char('-')
                    || ch == QLatin1Char('.') || ch == QLatin1Char('/') || ch == QLatin1Char(':');
            };
            int start = pos.second;
            int end = pos.second + 1;
            while (start > 0 && isWordChar(line->at(start - 1).ch)) --start;
            while (end < line->size() && isWordChar(line->at(end).ch)) ++end;
            selAnchorRow_ = selEndRow_ = pos.first;
            selAnchorCol_ = start;
            selEndCol_ = end;
            selectionActive_ = true;
            selecting_ = false;
            emit selectionChanged();
            update();
            event->accept();
            return;
        }
    }
    QQuickPaintedItem::mouseDoubleClickEvent(event);
}

void TerminalCanvas::wheelEvent(QWheelEvent *event)
{
    const int dy = event->angleDelta().y();
    if (dy != 0) {
        const int step = std::max(1, std::abs(dy) / 40);
        if (usingAltScreen_) {
            // Forward mouse wheel as arrow keys inside alt screen (less/htop/vim)
            const QByteArray seq = dy > 0 ? (appCursorKeys_ ? "\x1bOA" : "\x1b[A")
                                          : (appCursorKeys_ ? "\x1bOB" : "\x1b[B");
            for (int i = 0; i < std::min(step, 5); ++i) emitUserBytes(seq);
        } else {
            scrollLines(dy > 0 ? step : -step);
        }
        event->accept();
        return;
    }
    QQuickPaintedItem::wheelEvent(event);
}

void TerminalCanvas::focusInEvent(QFocusEvent *event)
{
    QQuickPaintedItem::focusInEvent(event);
    cursorBlinkOn_ = true;
    update();
}

void TerminalCanvas::focusOutEvent(QFocusEvent *event)
{
    QQuickPaintedItem::focusOutEvent(event);
    preeditString_.clear();
    update();
}
