#pragma once

#include <QColor>
#include <QFont>
#include <QPointer>
#include <QQuickPaintedItem>
#include <QString>
#include <QTimer>
#include <QVector>

#include <cstdint>
#include <deque>

class TerminalCanvas : public QQuickPaintedItem {
    Q_OBJECT
    Q_PROPERTY(QString sessionId READ sessionId WRITE setSessionId NOTIFY sessionIdChanged)
    Q_PROPERTY(QString fontFamily READ fontFamily WRITE setFontFamily NOTIFY fontChanged)
    Q_PROPERTY(int fontSize READ fontSize WRITE setFontSize NOTIFY fontChanged)
    Q_PROPERTY(QString themeName READ themeName WRITE setThemeName NOTIFY themeChanged)
    Q_PROPERTY(bool darkMode READ darkMode WRITE setDarkMode NOTIFY themeChanged)
    Q_PROPERTY(int cols READ cols NOTIFY gridSizeChanged)
    Q_PROPERTY(int rows READ rows NOTIFY gridSizeChanged)
    Q_PROPERTY(int scrollOffset READ scrollOffset NOTIFY scrollChanged)
    Q_PROPERTY(int maxScrollOffset READ maxScrollOffset NOTIFY scrollChanged)
    Q_PROPERTY(QString terminalTitle READ terminalTitle NOTIFY terminalTitleChanged)
    Q_PROPERTY(bool hasSelection READ hasSelection NOTIFY selectionChanged)
    Q_PROPERTY(QColor backgroundColor READ backgroundColor NOTIFY themeChanged)

public:
    explicit TerminalCanvas(QQuickItem *parent = nullptr);
    ~TerminalCanvas() override = default;

    QString sessionId() const { return sessionId_; }
    void setSessionId(const QString &id);

    QString fontFamily() const { return fontFamily_; }
    void setFontFamily(const QString &family);

    int fontSize() const { return fontSize_; }
    void setFontSize(int px);

    QString themeName() const { return themeName_; }
    void setThemeName(const QString &theme);

    bool darkMode() const { return darkMode_; }
    void setDarkMode(bool dark);

    int cols() const { return cols_; }
    int rows() const { return rows_; }
    int scrollOffset() const { return scrollOffset_; }
    int maxScrollOffset() const { return usingAltScreen_ ? 0 : static_cast<int>(scrollback_.size()); }
    QString terminalTitle() const { return terminalTitle_; }
    bool hasSelection() const;
    QColor backgroundColor() const { return bgColor_; }

    void paint(QPainter *painter) override;

    // Fast C++ entry point for direct streaming from NetcattyController
    void feedBytes(const QByteArray &bytes);
    void resetAndReplay(const QByteArray &bytes);

    Q_INVOKABLE void feedText(const QString &text);
    Q_INVOKABLE void feedBase64(const QString &b64);
    Q_INVOKABLE void resetAndReplayBase64(const QString &b64);
    Q_INVOKABLE void clear();
    Q_INVOKABLE void scrollLines(int delta);
    Q_INVOKABLE void scrollToBottom();
    Q_INVOKABLE QString selectedText() const;
    Q_INVOKABLE void copySelection();
    Q_INVOKABLE void pasteClipboard();
    Q_INVOKABLE void selectAll();
    Q_INVOKABLE void clearSelection();
    Q_INVOKABLE void sendSpecialKey(const QString &name);

signals:
    void sessionIdChanged();
    void fontChanged();
    void themeChanged();
    void gridSizeChanged(int cols, int rows);
    void scrollChanged();
    void terminalTitleChanged();
    void selectionChanged();
    void inputBytes(const QByteArray &data);
    void inputBase64(const QString &b64);
    void inputText(const QString &text);
    void bellTriggered();

protected:
    void geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry) override;
    void keyPressEvent(QKeyEvent *event) override;
    void inputMethodEvent(QInputMethodEvent *event) override;
    QVariant inputMethodQuery(Qt::InputMethodQuery query) const override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void wheelEvent(QWheelEvent *event) override;
    void focusInEvent(QFocusEvent *event) override;
    void focusOutEvent(QFocusEvent *event) override;

private:
    enum CellFlags : uint8_t {
        FlagBold = 1 << 0,
        FlagDim = 1 << 1,
        FlagItalic = 1 << 2,
        FlagUnderline = 1 << 3,
        FlagInverse = 1 << 4,
        FlagWide = 1 << 5,
        FlagWideCont = 1 << 6,
    };

    struct Cell {
        QString ch;
        uint32_t fg = 0; // 0 = default, 1..256 = indexed+1, 0x01RRGGBB = truecolor
        uint32_t bg = 0;
        uint8_t flags = 0;
    };

    struct CursorState {
        int col = 0;
        int row = 0;
        uint32_t fg = 0;
        uint32_t bg = 0;
        uint8_t flags = 0;
        bool wrapPending = false;
    };

    enum class ParseState {
        Normal,
        Esc,
        EscCharset,
        Csi,
        Osc,
        OscEsc,
        Dcs,
        DcsEsc,
    };

    struct Palette {
        QColor bg;
        QColor fg;
        QColor cursor;
        QColor selection;
        QColor ansi[16];
    };

    void updateMetrics();
    void applyPalette();
    void resizeGrid(int newCols, int newRows);
    void resetTerminalState(bool clearScrollback);

    void processByte(uint8_t b);
    void processCodepoint(char32_t cp);
    void handleCsi(char finalByte);
    void handleSgr(const QVector<int> &params);
    void handleDecPrivateMode(const QVector<int> &params, bool enable);
    void handleOsc();

    void putChar(const QString &ch, bool isWide);
    void lineFeed();
    void reverseIndex();
    void scrollUpRegion(int top, int bottom, int count, bool saveToScrollback);
    void scrollDownRegion(int top, int bottom, int count);
    void clearRow(QVector<Cell> &line, int fromCol, int toCol);
    Cell blankCell() const;

    void switchScreen(bool alt);
    QColor resolveColor(uint32_t encoded, bool isFg, bool bold) const;
    static QColor xterm256Color(int index, const QColor ansi16[16]);
    static bool isWideCodepoint(char32_t cp);

    void emitUserBytes(const QByteArray &data);
    void scheduleRepaint();
    QPair<int, int> pointToGridPos(const QPointF &pt) const;
    const QVector<Cell> *lineAtVirtualRow(int virtualRow) const;
    int totalVirtualRows() const;
    void normalizedSelection(int &startRow, int &startCol, int &endRow, int &endCol) const;

    QString sessionId_;
    QString fontFamily_;
    int fontSize_ = 13;
    QString themeName_ = QStringLiteral("auto");
    bool darkMode_ = true;

    QFont baseFont_;
    qreal cellW_ = 8.0;
    qreal cellH_ = 18.0;
    qreal cellAscent_ = 13.0;
    qreal padX_ = 10.0;
    qreal padY_ = 8.0;

    QColor bgColor_;
    QColor fgColor_;
    QColor cursorColor_;
    QColor selectionColor_;
    QColor ansiColors_[16];

    int cols_ = 80;
    int rows_ = 24;
    int scrollTop_ = 0;
    int scrollBottom_ = 23;
    int scrollOffset_ = 0;
    static constexpr int kMaxScrollback = 4000;

    QVector<QVector<Cell>> mainGrid_;
    QVector<QVector<Cell>> altGrid_;
    std::deque<QVector<Cell>> scrollback_;
    bool usingAltScreen_ = false;

    int curCol_ = 0;
    int curRow_ = 0;
    uint32_t curFg_ = 0;
    uint32_t curBg_ = 0;
    uint8_t curFlags_ = 0;
    bool wrapPending_ = false;
    bool autoWrap_ = true;
    bool cursorVisible_ = true;
    bool appCursorKeys_ = false;
    bool bracketedPaste_ = false;

    CursorState savedMainCursor_;
    CursorState savedAltCursor_;

    ParseState parseState_ = ParseState::Normal;
    QByteArray csiBuf_;
    QByteArray oscBuf_;
    uint32_t utf8Codepoint_ = 0;
    int utf8Remaining_ = 0;

    QString terminalTitle_;
    QString preeditString_;

    // Mouse selection in virtual row coordinates (0 = oldest scrollback line)
    bool selecting_ = false;
    bool selectionActive_ = false;
    int selAnchorRow_ = 0;
    int selAnchorCol_ = 0;
    int selEndRow_ = 0;
    int selEndCol_ = 0;

    QTimer *blinkTimer_ = nullptr;
    QTimer *repaintTimer_ = nullptr;
    bool cursorBlinkOn_ = true;
    bool repaintPending_ = false;
};
