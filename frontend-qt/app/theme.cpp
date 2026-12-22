#include "theme.h"
#include "accessibility.h"

#include <QGuiApplication>
#include <QEvent>
#include <QPalette>
#include <QSettings>
#include <QStyleHints>

namespace {

bool isValidStylePreset(const QString &preset) {
    return preset == QStringLiteral("apple")
        || preset == QStringLiteral("apple_studio")
        || preset == QStringLiteral("obsidian_pro")
        || preset == QStringLiteral("hardware_dot")
        || preset == QStringLiteral("gallery_dark")
        || preset == QStringLiteral("classic")
        || preset == QStringLiteral("swiss")
        || preset == QStringLiteral("pastel")
        || preset == QStringLiteral("amber")
        || preset == QStringLiteral("jade");
}

bool isValidHomeLayout(const QString &layout) {
    return layout == QStringLiteral("sidebar")
        || layout == QStringLiteral("minimal_rail")
        || layout == QStringLiteral("top_daily")
        || layout == QStringLiteral("dock_island")
        || layout == QStringLiteral("gallery_tiles")
        || layout == QStringLiteral("command_hub")
        || layout == QStringLiteral("console_list");
}

bool isValidStartupPage(const QString &page) {
    return page == QStringLiteral("platform.home")
        || page == QStringLiteral("mipo.memory");
}

QVariantMap makePresetColors(const QString &preset, bool dark) {
    if (preset == QStringLiteral("apple")) {
        return dark ? QVariantMap{
            {"canvas", "#080D1B"}, {"canvasTop", "#0D152B"}, {"canvasBottom", "#050914"},
            {"chrome", "#0B1122"}, {"chromeGlow", "#172242"}, {"sidebar", "#0F1629"},
            {"surface", "#11192D"}, {"surfaceRaised", "#17213C"}, {"surfaceElevated", "#1D2A4A"}, {"surfaceMuted", "#141D35"}, {"surfaceHover", "#1D2847"},
            {"cardHighlight", "#26355C"}, {"input", "#0D1324"}, {"inputFocus", "#16203B"},
            {"hover", "#1D2847"}, {"active", "#233259"},
            {"border", "#202D4C"}, {"borderSubtle", "#17223B"}, {"borderStrong", "#3A4E80"},
            {"windowBorder", "#3A4E80"}, {"windowBorderInactive", "#253356"}, {"windowInnerHighlight", "#1cffffff"},
            {"text", "#F5F7FF"}, {"textSecondary", "#CED6EC"}, {"muted", "#8D9BBF"}, {"faint", "#67769E"},
            {"accent", "#4A8CFF"}, {"accentHover", "#6BA1FF"}, {"accentText", "#8BB8FF"},
            {"accentSurface", "#17274D"}, {"accentSurfaceStrong", "#1F3466"}, {"accentBorder", "#3A5EA8"},
            {"accentSolid", "#567DFF"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#4A8CFF"}, {"brandGradientEnd", "#7C5CFF"}, {"brandGlow", "#F59E0B"},
            {"info", "#64D2FF"}, {"infoSurface", "#10283E"}, {"infoBorder", "#245A85"},
            {"purple", "#9D6BFF"}, {"purpleSurface", "#231942"}, {"purpleBorder", "#5E3FA6"},
            {"success", "#30D158"}, {"successSurface", "#0F291E"}, {"successBorder", "#1E663D"},
            {"warning", "#FF9F0A"}, {"warningSurface", "#2B2010"}, {"warningBorder", "#7D5414"},
            {"danger", "#FF5B6E"}, {"dangerText", "#FF9CA8"},
            {"dangerSurface", "#2D1520"}, {"dangerBorder", "#822A3D"},
            {"badgeNeutral", "#19233D"}, {"badgeNeutralBorder", "#2E3E66"},
            {"scrollbar", "#283659"}, {"scrollbarHover", "#3D5182"},
            {"shadow", "#b0000000"}, {"overlay", "#c8050812"}
        } : QVariantMap{
            {"canvas", "#F3F6FD"}, {"canvasTop", "#FFFFFF"}, {"canvasBottom", "#E8EEF9"},
            {"chrome", "#FBFBFD"}, {"chromeGlow", "#EFF3FA"}, {"sidebar", "#FFFFFF"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F6F8FD"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EFF3FA"}, {"surfaceHover", "#E7EDF8"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E7EDF8"}, {"active", "#DBE4F5"},
            {"border", "#D5DEF0"}, {"borderSubtle", "#E6ECF7"}, {"borderStrong", "#B2C1DE"},
            {"windowBorder", "#B2C1DE"}, {"windowBorderInactive", "#C4D0E8"}, {"windowInnerHighlight", "#90ffffff"},
            {"text", "#151926"}, {"textSecondary", "#3E475C"}, {"muted", "#64708A"}, {"faint", "#8B97B0"},
            {"accent", "#007AFF"}, {"accentHover", "#0062CC"}, {"accentText", "#0062CC"},
            {"accentSurface", "#E8F2FF"}, {"accentSurfaceStrong", "#D4E6FF"}, {"accentBorder", "#8FC0FF"},
            {"accentSolid", "#007AFF"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#007AFF"}, {"brandGradientEnd", "#5856D6"}, {"brandGlow", "#F59E0B"},
            {"info", "#0A84FF"}, {"infoSurface", "#EAF4FF"}, {"infoBorder", "#8BC6FF"},
            {"purple", "#AF52DE"}, {"purpleSurface", "#F4EBFA"}, {"purpleBorder", "#CE9FEA"},
            {"success", "#28CD41"}, {"successSurface", "#E8F8EC"}, {"successBorder", "#8CDAA0"},
            {"warning", "#FF9500"}, {"warningSurface", "#FFF3E0"}, {"warningBorder", "#FFC570"},
            {"danger", "#FF3B30"}, {"dangerText", "#C62820"},
            {"dangerSurface", "#FEECEB"}, {"dangerBorder", "#F5A39E"},
            {"badgeNeutral", "#EFF3FA"}, {"badgeNeutralBorder", "#CFD9ED"},
            {"scrollbar", "#C4CEDE"}, {"scrollbarHover", "#9AA9C2"},
            {"shadow", "#24151926"}, {"overlay", "#6e151926"}
        };
    }

    if (preset == QStringLiteral("apple_studio")) {
        return dark ? QVariantMap{
            {"canvas", "#141416"}, {"canvasTop", "#1A1A1D"}, {"canvasBottom", "#101012"},
            {"chrome", "#18181B"}, {"chromeGlow", "#242428"}, {"sidebar", "#18181B"},
            {"surface", "#1E1E22"}, {"surfaceRaised", "#252529"}, {"surfaceElevated", "#2C2C32"}, {"surfaceMuted", "#222226"}, {"surfaceHover", "#2B2B31"},
            {"cardHighlight", "#34343B"}, {"input", "#161618"}, {"inputFocus", "#202024"},
            {"hover", "#2B2B31"}, {"active", "#34343B"},
            {"border", "#323238"}, {"borderSubtle", "#25252A"}, {"borderStrong", "#4C4C54"},
            {"windowBorder", "#4A4A52"}, {"windowBorderInactive", "#323238"}, {"windowInnerHighlight", "#16ffffff"},
            {"text", "#F5F5F7"}, {"textSecondary", "#D1D1D6"}, {"muted", "#98989D"}, {"faint", "#6E6E73"},
            {"accent", "#0A84FF"}, {"accentHover", "#409CFF"}, {"accentText", "#70B5FF"},
            {"accentSurface", "#152538"}, {"accentSurfaceStrong", "#1C3552"}, {"accentBorder", "#2E5B8E"},
            {"accentSolid", "#0A84FF"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#0A84FF"}, {"brandGradientEnd", "#5E5CE6"}, {"brandGlow", "#FF9F0A"},
            {"info", "#64D2FF"}, {"infoSurface", "#122633"}, {"infoBorder", "#295875"},
            {"purple", "#BF5AF2"}, {"purpleSurface", "#271A33"}, {"purpleBorder", "#653C85"},
            {"success", "#30D158"}, {"successSurface", "#12291A"}, {"successBorder", "#236937"},
            {"warning", "#FF9F0A"}, {"warningSurface", "#2E2110"}, {"warningBorder", "#805818"},
            {"danger", "#FF453A"}, {"dangerText", "#FF8B84"},
            {"dangerSurface", "#301717"}, {"dangerBorder", "#872B27"},
            {"badgeNeutral", "#26262B"}, {"badgeNeutralBorder", "#3C3C42"},
            {"scrollbar", "#38383E"}, {"scrollbarHover", "#54545C"},
            {"shadow", "#a8000000"}, {"overlay", "#c408080a"}
        } : QVariantMap{
            {"canvas", "#F5F5F7"}, {"canvasTop", "#FFFFFF"}, {"canvasBottom", "#EBEBEF"},
            {"chrome", "#FAFAFC"}, {"chromeGlow", "#F0F0F5"}, {"sidebar", "#F5F5F7"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F7F7FA"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EFEFF4"}, {"surfaceHover", "#E9E9EE"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E9E9EE"}, {"active", "#DFDFE6"},
            {"border", "#D2D2D7"}, {"borderSubtle", "#E5E5EA"}, {"borderStrong", "#AEAEB2"},
            {"windowBorder", "#AEAEB2"}, {"windowBorderInactive", "#C0C0C6"}, {"windowInnerHighlight", "#90ffffff"},
            {"text", "#1D1D1F"}, {"textSecondary", "#424245"}, {"muted", "#6E6E73"}, {"faint", "#86868B"},
            {"accent", "#0071E3"}, {"accentHover", "#005BB8"}, {"accentText", "#0058B3"},
            {"accentSurface", "#EBF4FF"}, {"accentSurfaceStrong", "#D6E8FF"}, {"accentBorder", "#8CBDF2"},
            {"accentSolid", "#0071E3"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#0071E3"}, {"brandGradientEnd", "#5E5CE6"}, {"brandGlow", "#F59E0B"},
            {"info", "#0A84FF"}, {"infoSurface", "#ECF5FF"}, {"infoBorder", "#93C4FA"},
            {"purple", "#AF52DE"}, {"purpleSurface", "#F5ECF9"}, {"purpleBorder", "#D1A3EB"},
            {"success", "#28CD41"}, {"successSurface", "#E8F8EC"}, {"successBorder", "#8DD89E"},
            {"warning", "#FF9500"}, {"warningSurface", "#FFF3E0"}, {"warningBorder", "#F5C272"},
            {"danger", "#FF3B30"}, {"dangerText", "#C62820"},
            {"dangerSurface", "#FEECEB"}, {"dangerBorder", "#F5A5A0"},
            {"badgeNeutral", "#EFEFF4"}, {"badgeNeutralBorder", "#D2D2D7"},
            {"scrollbar", "#C7C7CC"}, {"scrollbarHover", "#9A9AA0"},
            {"shadow", "#221d1d1f"}, {"overlay", "#681d1d1f"}
        };
    }

    if (preset == QStringLiteral("obsidian_pro")) {
        return dark ? QVariantMap{
            {"canvas", "#09090B"}, {"canvasTop", "#0E0E12"}, {"canvasBottom", "#050507"},
            {"chrome", "#0B0B0E"}, {"chromeGlow", "#171721"}, {"sidebar", "#0D0D10"},
            {"surface", "#111115"}, {"surfaceRaised", "#17171D"}, {"surfaceElevated", "#1E1E26"}, {"surfaceMuted", "#141419"}, {"surfaceHover", "#1C1C24"},
            {"cardHighlight", "#2A2A36"}, {"input", "#0D0D11"}, {"inputFocus", "#16161F"},
            {"hover", "#1C1C24"}, {"active", "#242430"},
            {"border", "#24242E"}, {"borderSubtle", "#191920"}, {"borderStrong", "#444457"},
            {"windowBorder", "#404052"}, {"windowBorderInactive", "#24242E"}, {"windowInnerHighlight", "#18ffffff"},
            {"text", "#FAFAFA"}, {"textSecondary", "#D4D4D8"}, {"muted", "#8B8B96"}, {"faint", "#63636E"},
            {"accent", "#818CF8"}, {"accentHover", "#9BA4FA"}, {"accentText", "#C7CDFE"},
            {"accentSurface", "#17182E"}, {"accentSurfaceStrong", "#212345"}, {"accentBorder", "#484C94"},
            {"accentSolid", "#6366F1"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#6366F1"}, {"brandGradientEnd", "#A855F7"}, {"brandGlow", "#EAB308"},
            {"info", "#38BDF8"}, {"infoSurface", "#0F2230"}, {"infoBorder", "#245478"},
            {"purple", "#A78BFA"}, {"purpleSurface", "#1F1836"}, {"purpleBorder", "#564191"},
            {"success", "#34D399"}, {"successSurface", "#0E241C"}, {"successBorder", "#1E6148"},
            {"warning", "#EAB308"}, {"warningSurface", "#261F0D"}, {"warningBorder", "#755B15"},
            {"danger", "#F87171"}, {"dangerText", "#FCA5A5"},
            {"dangerSurface", "#2B1416"}, {"dangerBorder", "#7D2C32"},
            {"badgeNeutral", "#18181F"}, {"badgeNeutralBorder", "#2D2D38"},
            {"scrollbar", "#272730"}, {"scrollbarHover", "#3E3E4D"},
            {"shadow", "#b8000000"}, {"overlay", "#cc040406"}
        } : QVariantMap{
            {"canvas", "#F8F9FC"}, {"canvasTop", "#FFFFFF"}, {"canvasBottom", "#ECEEF5"},
            {"chrome", "#FFFFFF"}, {"chromeGlow", "#F2F4FA"}, {"sidebar", "#F4F5FA"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F6F7FB"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EFF1F7"}, {"surfaceHover", "#E6E9F2"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E6E9F2"}, {"active", "#DBE0EE"},
            {"border", "#D8DCE6"}, {"borderSubtle", "#E8EBF2"}, {"borderStrong", "#B2B8C9"},
            {"windowBorder", "#B2B8C9"}, {"windowBorderInactive", "#C5CAD8"}, {"windowInnerHighlight", "#80ffffff"},
            {"text", "#09090B"}, {"textSecondary", "#3F3F46"}, {"muted", "#6B6B76"}, {"faint", "#94949E"},
            {"accent", "#4F46E5"}, {"accentHover", "#4338CA"}, {"accentText", "#3730A3"},
            {"accentSurface", "#EEF2FF"}, {"accentSurfaceStrong", "#E0E7FF"}, {"accentBorder", "#A5B4FC"},
            {"accentSolid", "#4F46E5"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#4F46E5"}, {"brandGradientEnd", "#9333EA"}, {"brandGlow", "#CA8A04"},
            {"info", "#0284C7"}, {"infoSurface", "#E0F2FE"}, {"infoBorder", "#7DD3FC"},
            {"purple", "#7C3AED"}, {"purpleSurface", "#F3E8FF"}, {"purpleBorder", "#C4B5FD"},
            {"success", "#059669"}, {"successSurface", "#ECFDF5"}, {"successBorder", "#6EE7B7"},
            {"warning", "#CA8A04"}, {"warningSurface", "#FEF9C3"}, {"warningBorder", "#FDE047"},
            {"danger", "#DC2626"}, {"dangerText", "#991B1B"},
            {"dangerSurface", "#FEE2E2"}, {"dangerBorder", "#FCA5A5"},
            {"badgeNeutral", "#EFF1F7"}, {"badgeNeutralBorder", "#D1D5E2"},
            {"scrollbar", "#C4C9D6"}, {"scrollbarHover", "#9AA1B2"},
            {"shadow", "#2409090b"}, {"overlay", "#6a09090b"}
        };
    }

    if (preset == QStringLiteral("hardware_dot")) {
        return dark ? QVariantMap{
            {"canvas", "#0C0C0D"}, {"canvasTop", "#121214"}, {"canvasBottom", "#080809"},
            {"chrome", "#0E0E10"}, {"chromeGlow", "#19191C"}, {"sidebar", "#101012"},
            {"surface", "#141416"}, {"surfaceRaised", "#1B1B1E"}, {"surfaceElevated", "#222226"}, {"surfaceMuted", "#18181B"}, {"surfaceHover", "#242428"},
            {"cardHighlight", "#303036"}, {"input", "#101012"}, {"inputFocus", "#18181B"},
            {"hover", "#242428"}, {"active", "#2D2D32"},
            {"border", "#2E2E32"}, {"borderSubtle", "#202024"}, {"borderStrong", "#686870"},
            {"windowBorder", "#525259"}, {"windowBorderInactive", "#2E2E32"}, {"windowInnerHighlight", "#16ffffff"},
            {"text", "#F4F4F5"}, {"textSecondary", "#D4D4D8"}, {"muted", "#94949B"}, {"faint", "#686870"},
            {"accent", "#FF3B30"}, {"accentHover", "#FF5C52"}, {"accentText", "#FF9A94"},
            {"accentSurface", "#2E1514"}, {"accentSurfaceStrong", "#421B1A"}, {"accentBorder", "#9E2E28"},
            {"accentSolid", "#E11D2E"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#E11D2E"}, {"brandGradientEnd", "#F97316"}, {"brandGlow", "#FF3B30"},
            {"info", "#60A5FA"}, {"infoSurface", "#142238"}, {"infoBorder", "#2E4F80"},
            {"purple", "#C084FC"}, {"purpleSurface", "#241933"}, {"purpleBorder", "#5E3B85"},
            {"success", "#4ADE80"}, {"successSurface", "#14291C"}, {"successBorder", "#276640"},
            {"warning", "#FBBF24"}, {"warningSurface", "#2B2210"}, {"warningBorder", "#7D5E1D"},
            {"danger", "#FF453A"}, {"dangerText", "#FF8F88"},
            {"dangerSurface", "#301616"}, {"dangerBorder", "#852A2A"},
            {"badgeNeutral", "#1E1E22"}, {"badgeNeutralBorder", "#36363C"},
            {"scrollbar", "#303036"}, {"scrollbarHover", "#4A4A52"},
            {"shadow", "#b4000000"}, {"overlay", "#c8060607"}
        } : QVariantMap{
            {"canvas", "#F2F2F2"}, {"canvasTop", "#FAFAFA"}, {"canvasBottom", "#E5E5E5"},
            {"chrome", "#F5F5F5"}, {"chromeGlow", "#EAEAEA"}, {"sidebar", "#ECECEC"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F4F4F4"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EAEAEA"}, {"surfaceHover", "#E2E2E4"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E2E2E4"}, {"active", "#D6D6DA"},
            {"border", "#C4C4C8"}, {"borderSubtle", "#DCDCE0"}, {"borderStrong", "#141416"},
            {"windowBorder", "#141416"}, {"windowBorderInactive", "#A0A0A6"}, {"windowInnerHighlight", "#80ffffff"},
            {"text", "#111113"}, {"textSecondary", "#3B3B40"}, {"muted", "#626268"}, {"faint", "#8A8A92"},
            {"accent", "#E11D2E"}, {"accentHover", "#C41625"}, {"accentText", "#B01220"},
            {"accentSurface", "#FDECEE"}, {"accentSurfaceStrong", "#FAD7DC"}, {"accentBorder", "#E11D2E"},
            {"accentSolid", "#E11D2E"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#18181B"}, {"brandGradientEnd", "#E11D2E"}, {"brandGlow", "#E11D2E"},
            {"info", "#2563EB"}, {"infoSurface", "#EAF0FE"}, {"infoBorder", "#8FB0F7"},
            {"purple", "#7C3AED"}, {"purpleSurface", "#F1EBFC"}, {"purpleBorder", "#BCA3F5"},
            {"success", "#16A34A"}, {"successSurface", "#E8F8EE"}, {"successBorder", "#80D6A0"},
            {"warning", "#D97706"}, {"warningSurface", "#FDF3E3"}, {"warningBorder", "#F2BD70"},
            {"danger", "#DC2626"}, {"dangerText", "#991B1B"},
            {"dangerSurface", "#FEE2E2"}, {"dangerBorder", "#FCA5A5"},
            {"badgeNeutral", "#EAEAEA"}, {"badgeNeutralBorder", "#C8C8CC"},
            {"scrollbar", "#BCBCC2"}, {"scrollbarHover", "#8E8E96"},
            {"shadow", "#24111113"}, {"overlay", "#6a111113"}
        };
    }

    if (preset == QStringLiteral("gallery_dark")) {
        return dark ? QVariantMap{
            {"canvas", "#131419"}, {"canvasTop", "#191B22"}, {"canvasBottom", "#0E0F14"},
            {"chrome", "#16181F"}, {"chromeGlow", "#21242E"}, {"sidebar", "#181A21"},
            {"surface", "#1E2028"}, {"surfaceRaised", "#252833"}, {"surfaceElevated", "#2C303D"}, {"surfaceMuted", "#22252E"}, {"surfaceHover", "#2D313E"},
            {"cardHighlight", "#383D4D"}, {"input", "#171920"}, {"inputFocus", "#20232C"},
            {"hover", "#2D313E"}, {"active", "#363B4B"},
            {"border", "#2E3240"}, {"borderSubtle", "#242834"}, {"borderStrong", "#4C5369"},
            {"windowBorder", "#494F63"}, {"windowBorderInactive", "#2E3240"}, {"windowInnerHighlight", "#18ffffff"},
            {"text", "#F7F7F8"}, {"textSecondary", "#D6D8E0"}, {"muted", "#9499A8"}, {"faint", "#6D7385"},
            {"accent", "#FF8A3D"}, {"accentHover", "#FFA061"}, {"accentText", "#FFC49C"},
            {"accentSurface", "#2E2017"}, {"accentSurfaceStrong", "#422A1D"}, {"accentBorder", "#A65B2B"},
            {"accentSolid", "#F97316"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#FF8A3D"}, {"brandGradientEnd", "#38BDF8"}, {"brandGlow", "#FF8A3D"},
            {"info", "#38BDF8"}, {"infoSurface", "#122636"}, {"infoBorder", "#265B82"},
            {"purple", "#C084FC"}, {"purpleSurface", "#241B38"}, {"purpleBorder", "#5C3F94"},
            {"success", "#34D399"}, {"successSurface", "#112820"}, {"successBorder", "#21694F"},
            {"warning", "#FBBF24"}, {"warningSurface", "#2B2311"}, {"warningBorder", "#7D611E"},
            {"danger", "#FB7185"}, {"dangerText", "#FDA4AF"},
            {"dangerSurface", "#2E161E"}, {"dangerBorder", "#872E44"},
            {"badgeNeutral", "#242731"}, {"badgeNeutralBorder", "#363B4A"},
            {"scrollbar", "#303442"}, {"scrollbarHover", "#484F63"},
            {"shadow", "#b0000000"}, {"overlay", "#c4090a0e"}
        } : QVariantMap{
            {"canvas", "#F7F6F3"}, {"canvasTop", "#FFFFFF"}, {"canvasBottom", "#ECEAE3"},
            {"chrome", "#FAF9F6"}, {"chromeGlow", "#F1EFE8"}, {"sidebar", "#F2F0EB"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F6F5F0"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EFEDE6"}, {"surfaceHover", "#E7E4DC"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E7E4DC"}, {"active", "#DDD9CE"},
            {"border", "#DFDCD4"}, {"borderSubtle", "#ECEAE2"}, {"borderStrong", "#BEB9AC"},
            {"windowBorder", "#BEB9AC"}, {"windowBorderInactive", "#CFCCC2"}, {"windowInnerHighlight", "#90ffffff"},
            {"text", "#1B1B1D"}, {"textSecondary", "#474649"}, {"muted", "#706E73"}, {"faint", "#969499"},
            {"accent", "#EA580C"}, {"accentHover", "#C2410C"}, {"accentText", "#9A3412"},
            {"accentSurface", "#FFF2EA"}, {"accentSurfaceStrong", "#FFE2D1"}, {"accentBorder", "#FDBA8C"},
            {"accentSolid", "#EA580C"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#EA580C"}, {"brandGradientEnd", "#0284C7"}, {"brandGlow", "#EA580C"},
            {"info", "#0284C7"}, {"infoSurface", "#E8F5FC"}, {"infoBorder", "#8BD0F5"},
            {"purple", "#7C3AED"}, {"purpleSurface", "#F2ECFC"}, {"purpleBorder", "#C2A8F5"},
            {"success", "#059669"}, {"successSurface", "#E8F8F1"}, {"successBorder", "#7DD8B4"},
            {"warning", "#D97706"}, {"warningSurface", "#FDF2E2"}, {"warningBorder", "#F2BE72"},
            {"danger", "#E11D48"}, {"dangerText", "#9F1239"},
            {"dangerSurface", "#FEEBF0"}, {"dangerBorder", "#F7A6BA"},
            {"badgeNeutral", "#EFEDE6"}, {"badgeNeutralBorder", "#D5D1C6"},
            {"scrollbar", "#CBC7BC"}, {"scrollbarHover", "#A39F93"},
            {"shadow", "#241b1b1d"}, {"overlay", "#6a1b1b1d"}
        };
    }

    if (preset == QStringLiteral("swiss")) {
        return dark ? QVariantMap{
            {"canvas", "#171614"}, {"canvasTop", "#1D1B18"}, {"canvasBottom", "#12110F"},
            {"chrome", "#1F1D1A"}, {"chromeGlow", "#2A2622"}, {"sidebar", "#1C1A17"},
            {"surface", "#23201D"}, {"surfaceRaised", "#2B2723"}, {"surfaceElevated", "#332E29"}, {"surfaceMuted", "#26231F"}, {"surfaceHover", "#322D28"},
            {"cardHighlight", "#38332D"}, {"input", "#1B1916"}, {"inputFocus", "#26231E"},
            {"hover", "#322D28"}, {"active", "#3D362F"},
            {"border", "#665E53"}, {"borderSubtle", "#3A352E"}, {"borderStrong", "#DDD6C8"},
            {"windowBorder", "#DDD6C8"}, {"windowBorderInactive", "#665E53"}, {"windowInnerHighlight", "#18ffffff"},
            {"text", "#F5F2EB"}, {"textSecondary", "#DAD4C7"}, {"muted", "#B0A899"}, {"faint", "#847C6E"},
            {"accent", "#FF5B3E"}, {"accentHover", "#FF7359"}, {"accentText", "#FFB6A8"},
            {"accentSurface", "#361D19"}, {"accentSurfaceStrong", "#4B241E"}, {"accentBorder", "#B94430"},
            {"accentSolid", "#E5482E"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#3A1E1A"}, {"brandGradientEnd", "#63281E"}, {"brandGlow", "#FBBF24"},
            {"info", "#60A5FA"}, {"infoSurface", "#17253D"}, {"infoBorder", "#2D4F85"},
            {"purple", "#A78BFA"}, {"purpleSurface", "#251E3B"}, {"purpleBorder", "#56438F"},
            {"success", "#4ADE80"}, {"successSurface", "#162A1F"}, {"successBorder", "#2B6A44"},
            {"warning", "#FBBF24"}, {"warningSurface", "#2B2214"}, {"warningBorder", "#7D5D20"},
            {"danger", "#F87171"}, {"dangerText", "#FCA5A5"},
            {"dangerSurface", "#331819"}, {"dangerBorder", "#8A3336"},
            {"badgeNeutral", "#2B2723"}, {"badgeNeutralBorder", "#524B42"},
            {"scrollbar", "#474139"}, {"scrollbarHover", "#635B50"},
            {"shadow", "#a8000000"}, {"overlay", "#c8100f0d"}
        } : QVariantMap{
            {"canvas", "#F4F1EA"}, {"canvasTop", "#F8F5EE"}, {"canvasBottom", "#ECE7DC"},
            {"chrome", "#EBE6DC"}, {"chromeGlow", "#F4F0E7"}, {"sidebar", "#E9E3D7"},
            {"surface", "#FBF9F4"}, {"surfaceRaised", "#F2EDE3"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EEE9DE"}, {"surfaceHover", "#E6DFD1"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E6DFD1"}, {"active", "#DDD4C3"},
            {"border", "#2D2926"}, {"borderSubtle", "#C6BEB0"}, {"borderStrong", "#141210"},
            {"windowBorder", "#141210"}, {"windowBorderInactive", "#78716C"}, {"windowInnerHighlight", "#70ffffff"},
            {"text", "#141210"}, {"textSecondary", "#44403C"}, {"muted", "#57534E"}, {"faint", "#78716C"},
            {"accent", "#D9381E"}, {"accentHover", "#BC2D16"}, {"accentText", "#B22711"},
            {"accentSurface", "#FBE9E5"}, {"accentSurfaceStrong", "#F6D5CE"}, {"accentBorder", "#D9381E"},
            {"accentSolid", "#D9381E"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#B92D17"}, {"brandGradientEnd", "#D9381E"}, {"brandGlow", "#B45309"},
            {"info", "#1D4ED8"}, {"infoSurface", "#E8EEFB"}, {"infoBorder", "#88A4EA"},
            {"purple", "#6D28D9"}, {"purpleSurface", "#EFEAFB"}, {"purpleBorder", "#B59CEB"},
            {"success", "#15803D"}, {"successSurface", "#E6F4EB"}, {"successBorder", "#7CC396"},
            {"warning", "#B45309"}, {"warningSurface", "#FBF0DE"}, {"warningBorder", "#DFAD65"},
            {"danger", "#B91C1C"}, {"dangerText", "#991B1B"},
            {"dangerSurface", "#FBEAEA"}, {"dangerBorder", "#DF9696"},
            {"badgeNeutral", "#EAE4D7"}, {"badgeNeutralBorder", "#B8B0A0"},
            {"scrollbar", "#BFB7A8"}, {"scrollbarHover", "#8F8779"},
            {"shadow", "#2b141210"}, {"overlay", "#7a141210"}
        };
    }

    if (preset == QStringLiteral("pastel")) {
        return dark ? QVariantMap{
            {"canvas", "#20221F"}, {"canvasTop", "#252824"}, {"canvasBottom", "#1A1C19"},
            {"chrome", "#262925"}, {"chromeGlow", "#30342F"}, {"sidebar", "#232622"},
            {"surface", "#2B2F2A"}, {"surfaceRaised", "#323731"}, {"surfaceElevated", "#383E37"}, {"surfaceMuted", "#2F342E"}, {"surfaceHover", "#393F38"},
            {"cardHighlight", "#3E453D"}, {"input", "#242723"}, {"inputFocus", "#2E332D"},
            {"hover", "#393F38"}, {"active", "#424941"},
            {"border", "#424841"}, {"borderSubtle", "#343933"}, {"borderStrong", "#5D6B5F"},
            {"windowBorder", "#5D6B5F"}, {"windowBorderInactive", "#424841"}, {"windowInnerHighlight", "#18ffffff"},
            {"text", "#EBE7DF"}, {"textSecondary", "#D3CEC4"}, {"muted", "#A8A49B"}, {"faint", "#858178"},
            {"accent", "#94B89F"}, {"accentHover", "#A6C6AF"}, {"accentText", "#B7D6C0"},
            {"accentSurface", "#2B3A30"}, {"accentSurfaceStrong", "#364A3D"}, {"accentBorder", "#678A71"},
            {"accentSolid", "#6D9479"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#3A4F41"}, {"brandGradientEnd", "#5D7D67"}, {"brandGlow", "#DFA490"},
            {"info", "#89B4D8"}, {"infoSurface", "#24323D"}, {"infoBorder", "#4D6D87"},
            {"purple", "#B6A6D6"}, {"purpleSurface", "#2E2A3A"}, {"purpleBorder", "#655B85"},
            {"success", "#8CC29E"}, {"successSurface", "#23362A"}, {"successBorder", "#4E8260"},
            {"warning", "#E0A78D"}, {"warningSurface", "#3A2C25"}, {"warningBorder", "#8A6250"},
            {"danger", "#DF8A8A"}, {"dangerText", "#F2B8B8"},
            {"dangerSurface", "#3A2626"}, {"dangerBorder", "#875353"},
            {"badgeNeutral", "#323731"}, {"badgeNeutralBorder", "#4B524A"},
            {"scrollbar", "#495048"}, {"scrollbarHover", "#636C61"},
            {"shadow", "#99000000"}, {"overlay", "#b8141614"}
        } : QVariantMap{
            {"canvas", "#F6F4EF"}, {"canvasTop", "#FAF8F4"}, {"canvasBottom", "#EDE9E0"},
            {"chrome", "#FAF8F4"}, {"chromeGlow", "#F1EDE4"}, {"sidebar", "#EFEAE2"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F8F5EE"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#F1ECE3"}, {"surfaceHover", "#EDE7DC"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#EDE7DC"}, {"active", "#E3DBD0"},
            {"border", "#DFD8CC"}, {"borderSubtle", "#EAE4DA"}, {"borderStrong", "#C3BAA9"},
            {"windowBorder", "#C3BAA9"}, {"windowBorderInactive", "#DDD6CA"}, {"windowInnerHighlight", "#70ffffff"},
            {"text", "#2F332E"}, {"textSecondary", "#4D524B"}, {"muted", "#6B6E66"}, {"faint", "#91948B"},
            {"accent", "#5F856B"}, {"accentHover", "#4F725A"}, {"accentText", "#43644E"},
            {"accentSurface", "#EAF2EC"}, {"accentSurfaceStrong", "#D9E8DE"}, {"accentBorder", "#98B8A1"},
            {"accentSolid", "#5F856B"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#5F856B"}, {"brandGradientEnd", "#849E7D"}, {"brandGlow", "#C9826B"},
            {"info", "#547DA1"}, {"infoSurface", "#EAF1F7"}, {"infoBorder", "#A2BED6"},
            {"purple", "#7C6FA1"}, {"purpleSurface", "#EFEBF7"}, {"purpleBorder", "#B9AFD6"},
            {"success", "#4F7D5D"}, {"successSurface", "#E8F3EB"}, {"successBorder", "#9AC4A7"},
            {"warning", "#C2785C"}, {"warningSurface", "#F9EDE8"}, {"warningBorder", "#DFAC98"},
            {"danger", "#B85C5C"}, {"dangerText", "#964444"},
            {"dangerSurface", "#F9EAE9"}, {"dangerBorder", "#DDA5A5"},
            {"badgeNeutral", "#EFEAE2"}, {"badgeNeutralBorder", "#D7D0C3"},
            {"scrollbar", "#CFC8BA"}, {"scrollbarHover", "#ADA595"},
            {"shadow", "#245a5246"}, {"overlay", "#6e2f332e"}
        };
    }

    if (preset == QStringLiteral("amber")) {
        return dark ? QVariantMap{
            {"canvas", "#0F1012"}, {"canvasTop", "#15171A"}, {"canvasBottom", "#090A0C"},
            {"chrome", "#16181B"}, {"chromeGlow", "#232018"}, {"sidebar", "#131518"},
            {"surface", "#1B1E22"}, {"surfaceRaised", "#22262C"}, {"surfaceElevated", "#292E36"}, {"surfaceMuted", "#1E2126"}, {"surfaceHover", "#272B32"},
            {"cardHighlight", "#2E333B"}, {"input", "#121417"}, {"inputFocus", "#1B1E23"},
            {"hover", "#272B32"}, {"active", "#322B1E"},
            {"border", "#3D3220"}, {"borderSubtle", "#26231C"}, {"borderStrong", "#8C6320"},
            {"windowBorder", "#8C6320"}, {"windowBorderInactive", "#3D3220"}, {"windowInnerHighlight", "#18ffffff"},
            {"text", "#F3EFE6"}, {"textSecondary", "#D6CFC1"}, {"muted", "#A6A095"}, {"faint", "#7A746B"},
            {"accent", "#F59E0B"}, {"accentHover", "#FBBF24"}, {"accentText", "#FCD34D"},
            {"accentSurface", "#2B2111"}, {"accentSurfaceStrong", "#3B2C14"}, {"accentBorder", "#9C6711"},
            {"accentSolid", "#D97706"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#3A280E"}, {"brandGradientEnd", "#78460C"}, {"brandGlow", "#FBBF24"},
            {"info", "#60A5FA"}, {"infoSurface", "#152136"}, {"infoBorder", "#2E4C80"},
            {"purple", "#C084FC"}, {"purpleSurface", "#271A38"}, {"purpleBorder", "#5D3B8A"},
            {"success", "#4ADE80"}, {"successSurface", "#13291D"}, {"successBorder", "#2B6A44"},
            {"warning", "#FBBF24"}, {"warningSurface", "#2C2210"}, {"warningBorder", "#856217"},
            {"danger", "#F87171"}, {"dangerText", "#FCA5A5"},
            {"dangerSurface", "#2E1718"}, {"dangerBorder", "#7F3033"},
            {"badgeNeutral", "#22262C"}, {"badgeNeutralBorder", "#3B3730"},
            {"scrollbar", "#38342E"}, {"scrollbarHover", "#544C3F"},
            {"shadow", "#ad000000"}, {"overlay", "#cc08090a"}
        } : QVariantMap{
            {"canvas", "#F6F3EC"}, {"canvasTop", "#FBF9F4"}, {"canvasBottom", "#EAE4D7"},
            {"chrome", "#FBF9F4"}, {"chromeGlow", "#F3ECE0"}, {"sidebar", "#EDE8DC"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F6F2E9"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EFE9DC"}, {"surfaceHover", "#EAE2D3"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#EAE2D3"}, {"active", "#E0D4BE"},
            {"border", "#DCCEB6"}, {"borderSubtle", "#EAE1CF"}, {"borderStrong", "#B99A6B"},
            {"windowBorder", "#B99A6B"}, {"windowBorderInactive", "#CBB693"}, {"windowInnerHighlight", "#70ffffff"},
            {"text", "#1C1917"}, {"textSecondary", "#44403C"}, {"muted", "#6B6257"}, {"faint", "#948A7C"},
            {"accent", "#B45309"}, {"accentHover", "#92400E"}, {"accentText", "#92400E"},
            {"accentSurface", "#FBF0DE"}, {"accentSurfaceStrong", "#F6E0BE"}, {"accentBorder", "#D69C53"},
            {"accentSolid", "#B45309"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#92400E"}, {"brandGradientEnd", "#C2590F"}, {"brandGlow", "#D97706"},
            {"info", "#2563EB"}, {"infoSurface", "#EAF1FE"}, {"infoBorder", "#93B7FA"},
            {"purple", "#7C3AED"}, {"purpleSurface", "#F1EBFD"}, {"purpleBorder", "#BBA1F5"},
            {"success", "#15803D"}, {"successSurface", "#E7F5EC"}, {"successBorder", "#86CCA0"},
            {"warning", "#B45309"}, {"warningSurface", "#FDF2E0"}, {"warningBorder", "#DFB168"},
            {"danger", "#B91C1C"}, {"dangerText", "#991B1B"},
            {"dangerSurface", "#FBEAEA"}, {"dangerBorder", "#DF9696"},
            {"badgeNeutral", "#EFE9DC"}, {"badgeNeutralBorder", "#D2C4AA"},
            {"scrollbar", "#CABCA3"}, {"scrollbarHover", "#A69478"},
            {"shadow", "#261c1917"}, {"overlay", "#7a1c1917"}
        };
    }

    if (preset == QStringLiteral("jade")) {
        return dark ? QVariantMap{
            {"canvas", "#0C1714"}, {"canvasTop", "#101F1B"}, {"canvasBottom", "#08100D"},
            {"chrome", "#111F1B"}, {"chromeGlow", "#192E28"}, {"sidebar", "#0F1C18"},
            {"surface", "#152621"}, {"surfaceRaised", "#1B302A"}, {"surfaceElevated", "#223B34"}, {"surfaceMuted", "#182A25"}, {"surfaceHover", "#213831"},
            {"cardHighlight", "#26423A"}, {"input", "#0E1A16"}, {"inputFocus", "#162923"},
            {"hover", "#213831"}, {"active", "#2A443C"},
            {"border", "#2D473E"}, {"borderSubtle", "#1E332C"}, {"borderStrong", "#8C774B"},
            {"windowBorder", "#8C774B"}, {"windowBorderInactive", "#2D473E"}, {"windowInnerHighlight", "#18ffffff"},
            {"text", "#EEF3EF"}, {"textSecondary", "#CEDBD3"}, {"muted", "#9EB3AA"}, {"faint", "#70857C"},
            {"accent", "#D8BA7A"}, {"accentHover", "#E3CA93"}, {"accentText", "#EAD6A7"},
            {"accentSurface", "#25291E"}, {"accentSurfaceStrong", "#333726"}, {"accentBorder", "#8A7343"},
            {"accentSolid", "#B5944E"}, {"accentOnSolid", "#0C1714"},
            {"brandGradientStart", "#1A332B"}, {"brandGradientEnd", "#5E512E"}, {"brandGlow", "#D8BA7A"},
            {"info", "#5EEAD4"}, {"infoSurface", "#122D2A"}, {"infoBorder", "#2E7068"},
            {"purple", "#A5B4FC"}, {"purpleSurface", "#1D243B"}, {"purpleBorder", "#49578F"},
            {"success", "#4ADE80"}, {"successSurface", "#112B1E"}, {"successBorder", "#2A6B47"},
            {"warning", "#EAB308"}, {"warningSurface", "#292512"}, {"warningBorder", "#7D681B"},
            {"danger", "#FB7185"}, {"dangerText", "#FDA4AF"},
            {"dangerSurface", "#2E1720"}, {"dangerBorder", "#80334C"},
            {"badgeNeutral", "#1B302A"}, {"badgeNeutralBorder", "#324F46"},
            {"scrollbar", "#2D4A40"}, {"scrollbarHover", "#436B5D"},
            {"shadow", "#a8000000"}, {"overlay", "#c8060d0b"}
        } : QVariantMap{
            {"canvas", "#F2F6F3"}, {"canvasTop", "#F7FAF8"}, {"canvasBottom", "#E6EEE8"},
            {"chrome", "#FAFCFA"}, {"chromeGlow", "#EBF3EE"}, {"sidebar", "#E7EFE9"},
            {"surface", "#FFFFFF"}, {"surfaceRaised", "#F4F8F5"}, {"surfaceElevated", "#FFFFFF"}, {"surfaceMuted", "#EBF2ED"}, {"surfaceHover", "#E3ECE5"},
            {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
            {"hover", "#E3ECE5"}, {"active", "#D7E4DA"},
            {"border", "#CEDFD3"}, {"borderSubtle", "#E1EDE4"}, {"borderStrong", "#A48B56"},
            {"windowBorder", "#A48B56"}, {"windowBorderInactive", "#BACCB9"}, {"windowInnerHighlight", "#70ffffff"},
            {"text", "#11241C"}, {"textSecondary", "#324D41"}, {"muted", "#4B6358"}, {"faint", "#778F84"},
            {"accent", "#9A732A"}, {"accentHover", "#7E5D1F"}, {"accentText", "#78571B"},
            {"accentSurface", "#F6EFE0"}, {"accentSurfaceStrong", "#EDE0C4"}, {"accentBorder", "#C7A76B"},
            {"accentSolid", "#9A732A"}, {"accentOnSolid", "#FFFFFF"},
            {"brandGradientStart", "#1A4D3E"}, {"brandGradientEnd", "#8F6B26"}, {"brandGlow", "#B88933"},
            {"info", "#0F766E"}, {"infoSurface", "#E6F5F3"}, {"infoBorder", "#85CBC3"},
            {"purple", "#4F46E5"}, {"purpleSurface", "#ECEBFF"}, {"purpleBorder", "#A8A4F2"},
            {"success", "#047857"}, {"successSurface", "#E5F5EF"}, {"successBorder", "#84CBB2"},
            {"warning", "#B45309"}, {"warningSurface", "#FDF3E2"}, {"warningBorder", "#E0B36B"},
            {"danger", "#BE123C"}, {"dangerText", "#9F1239"},
            {"dangerSurface", "#FCE9EE"}, {"dangerBorder", "#E295A8"},
            {"badgeNeutral", "#EBF2ED"}, {"badgeNeutralBorder", "#C6D9CC"},
            {"scrollbar", "#BDD1C4"}, {"scrollbarHover", "#96B3A0"},
            {"shadow", "#2411241c"}, {"overlay", "#7311241c"}
        };
    }

    // Default: "classic" (Clean Slate-Blue Dark/Light)
    return dark ? QVariantMap{
        {"canvas", "#070B16"}, {"canvasTop", "#0C1326"}, {"canvasBottom", "#050811"},
        {"chrome", "#090E1D"}, {"chromeGlow", "#162040"}, {"sidebar", "#090E1C"},
        {"surface", "#0E1529"}, {"surfaceRaised", "#131C35"}, {"surfaceElevated", "#182342"}, {"surfaceMuted", "#141D36"}, {"surfaceHover", "#1A2544"},
        {"cardHighlight", "#1F2D52"}, {"input", "#0B1122"}, {"inputFocus", "#111A33"},
        {"hover", "#1A2544"}, {"active", "#223059"},
        {"border", "#202C4D"}, {"borderSubtle", "#161F38"}, {"borderStrong", "#314372"},
        {"windowBorder", "#334574"}, {"windowBorderInactive", "#202C4D"}, {"windowInnerHighlight", "#18ffffff"},
        {"text", "#F3F6FE"}, {"textSecondary", "#CBD5EC"}, {"muted", "#8A99BC"}, {"faint", "#6F80A8"},
        {"accent", "#6382FF"}, {"accentHover", "#7B97FF"}, {"accentText", "#C4D4FF"},
        {"accentSurface", "#141D3D"}, {"accentSurfaceStrong", "#1C2A57"}, {"accentBorder", "#3B529E"},
        {"accentSolid", "#4F6EF7"}, {"accentOnSolid", "#FFFFFF"},
        {"brandGradientStart", "#11182E"}, {"brandGradientEnd", "#253B7A"}, {"brandGlow", "#F5C469"},
        {"info", "#68A8FF"}, {"infoSurface", "#101E38"}, {"infoBorder", "#2B4E8A"},
        {"purple", "#8E95FF"}, {"purpleSurface", "#181A3D"}, {"purpleBorder", "#484E9C"},
        {"success", "#42C49E"}, {"successSurface", "#0F2426"}, {"successBorder", "#25665C"},
        {"warning", "#F5C469"}, {"warningSurface", "#241D14"}, {"warningBorder", "#7A5D28"},
        {"danger", "#E86A7D"}, {"dangerText", "#FFB5C0"},
        {"dangerSurface", "#281520"}, {"dangerBorder", "#7D3045"},
        {"badgeNeutral", "#141D36"}, {"badgeNeutralBorder", "#26345C"},
        {"scrollbar", "#273459"}, {"scrollbarHover", "#3B4D7D"},
        {"shadow", "#a0000000"}, {"overlay", "#c4050812"}
    } : QVariantMap{
        {"canvas", "#F3F6FC"}, {"canvasTop", "#F8FAFF"}, {"canvasBottom", "#EBF0FA"},
        {"chrome", "#FFFFFF"}, {"chromeGlow", "#EDF2FC"}, {"sidebar", "#F6F8FD"},
        {"surface", "#FFFFFF"}, {"surfaceRaised", "#F7F9FE"}, {"surfaceElevated", "#EEF2FA"}, {"surfaceMuted", "#EDF1FA"}, {"surfaceHover", "#E8EEFA"},
        {"cardHighlight", "#FFFFFF"}, {"input", "#FFFFFF"}, {"inputFocus", "#FFFFFF"},
        {"hover", "#E8EEFA"}, {"active", "#DCE5F7"},
        {"border", "#DDE4F2"}, {"borderSubtle", "#E9EEF8"}, {"borderStrong", "#C2CEE6"},
        {"windowBorder", "#B0BDD6"}, {"windowBorderInactive", "#CAD4E6"}, {"windowInnerHighlight", "#70ffffff"},
        {"text", "#0F172A"}, {"textSecondary", "#36425C"}, {"muted", "#61708F"}, {"faint", "#8795B3"},
        {"accent", "#3D5AF1"}, {"accentHover", "#2F4AE0"}, {"accentText", "#2B44C4"},
        {"accentSurface", "#EDF1FF"}, {"accentSurfaceStrong", "#DDE5FF"}, {"accentBorder", "#A8B9F8"},
        {"accentSolid", "#3D5AF1"}, {"accentOnSolid", "#FFFFFF"},
        {"brandGradientStart", "#4A409C"}, {"brandGradientEnd", "#245DBB"}, {"brandGlow", "#B87A14"},
        {"info", "#2B6BE0"}, {"infoSurface", "#EBF3FF"}, {"infoBorder", "#A5C6FA"},
        {"purple", "#5A5CE0"}, {"purpleSurface", "#EFEFFF"}, {"purpleBorder", "#BBBDF5"},
        {"success", "#1D8A6B"}, {"successSurface", "#E8F7F2"}, {"successBorder", "#9BD6C4"},
        {"warning", "#B87A14"}, {"warningSurface", "#FDF5E4"}, {"warningBorder", "#E6C682"},
        {"danger", "#C83E52"}, {"dangerText", "#A42C3E"},
        {"dangerSurface", "#FCECEF"}, {"dangerBorder", "#E8AEB7"},
        {"badgeNeutral", "#EDF1FA"}, {"badgeNeutralBorder", "#D2DBEE"},
        {"scrollbar", "#C5D0E6"}, {"scrollbarHover", "#9FAFD1"},
        {"shadow", "#260f172a"}, {"overlay", "#7a0a1020"}
    };
}

QVariantMap makePresetGraphTokens(const QString &preset, const QVariantMap &colors, bool dark, bool reducedMotion, qreal rotationSpeed) {
    QVariantMap graph = dark ? QVariantMap{
        {"dark", true}, {"reducedMotion", reducedMotion}, {"rotationSpeed", rotationSpeed},
        {"focusDurationMs", 850}, {"hoverDurationMs", 180}, {"selectionDurationMs", 280},
        {"background", colors.value(QStringLiteral("canvasBottom")).toString()},
        {"backgroundCenter", colors.value(QStringLiteral("surfaceElevated")).toString()},
        {"surface", colors.value(QStringLiteral("surface")).toString()},
        {"surfaceHover", colors.value(QStringLiteral("hover")).toString()},
        {"border", colors.value(QStringLiteral("border")).toString()},
        {"textPrimary", colors.value(QStringLiteral("text")).toString()},
        {"textSecondary", colors.value(QStringLiteral("muted")).toString()},
        {"accent", colors.value(QStringLiteral("accent")).toString()},
        {"selectedRing", colors.value(QStringLiteral("warning")).toString()},
        {"tooltipBackground", colors.value(QStringLiteral("surfaceElevated")).toString()},
        {"line", "#6E82B4"},
        {"particle", "#7C97FF"},
        {"core", colors.value(QStringLiteral("warning")).toString()},
        {"neutral", colors.value(QStringLiteral("muted")).toString()},
        {"unknown", colors.value(QStringLiteral("muted")).toString()},
        {"task", colors.value(QStringLiteral("warning")).toString()},
        {"experience", colors.value(QStringLiteral("purple")).toString()},
        {"skill", colors.value(QStringLiteral("info")).toString()},
        {"evidence", colors.value(QStringLiteral("danger")).toString()},
        {"knowledge", colors.value(QStringLiteral("success")).toString()},
        {"workflow", colors.value(QStringLiteral("accent")).toString()}
    } : QVariantMap{
        {"dark", false}, {"reducedMotion", reducedMotion}, {"rotationSpeed", rotationSpeed},
        {"focusDurationMs", 650}, {"hoverDurationMs", 150}, {"selectionDurationMs", 220},
        {"background", colors.value(QStringLiteral("canvas")).toString()},
        {"backgroundCenter", colors.value(QStringLiteral("canvasTop")).toString()},
        {"surface", colors.value(QStringLiteral("surface")).toString()},
        {"surfaceHover", colors.value(QStringLiteral("hover")).toString()},
        {"border", colors.value(QStringLiteral("border")).toString()},
        {"textPrimary", colors.value(QStringLiteral("text")).toString()},
        {"textSecondary", colors.value(QStringLiteral("muted")).toString()},
        {"accent", colors.value(QStringLiteral("accent")).toString()},
        {"selectedRing", colors.value(QStringLiteral("warning")).toString()},
        {"tooltipBackground", colors.value(QStringLiteral("surface")).toString()},
        {"line", "#7D8FB0"},
        {"particle", "#8FA4CC"},
        {"core", colors.value(QStringLiteral("accent")).toString()},
        {"neutral", colors.value(QStringLiteral("muted")).toString()},
        {"unknown", colors.value(QStringLiteral("muted")).toString()},
        {"task", colors.value(QStringLiteral("warning")).toString()},
        {"experience", colors.value(QStringLiteral("purple")).toString()},
        {"skill", colors.value(QStringLiteral("info")).toString()},
        {"evidence", colors.value(QStringLiteral("danger")).toString()},
        {"knowledge", colors.value(QStringLiteral("success")).toString()},
        {"workflow", colors.value(QStringLiteral("accent")).toString()}
    };
    if (preset == QStringLiteral("apple") || preset == QStringLiteral("apple_studio")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#5A82B8") : QStringLiteral("#7FA8D9"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    } else if (preset == QStringLiteral("obsidian_pro")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#5E63A8") : QStringLiteral("#7B81C9"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    } else if (preset == QStringLiteral("hardware_dot")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#8A8A94") : QStringLiteral("#71717A"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    } else if (preset == QStringLiteral("gallery_dark")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#6E778F") : QStringLiteral("#8A8E9E"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    } else if (preset == QStringLiteral("swiss")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#9E9586") : QStringLiteral("#78716C"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    } else if (preset == QStringLiteral("pastel")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#7E9183") : QStringLiteral("#9AB0A0"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("warning")).toString());
    } else if (preset == QStringLiteral("amber")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#A8792A") : QStringLiteral("#B9955A"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    } else if (preset == QStringLiteral("jade")) {
        graph.insert(QStringLiteral("line"), dark ? QStringLiteral("#5D8273") : QStringLiteral("#6E9484"));
        graph.insert(QStringLiteral("particle"), colors.value(QStringLiteral("accent")).toString());
    }
    return graph;
}

QVariantMap makeStyleTokens(const QString &preset, bool dark, const QVariantMap &colors) {
    const QString accent = colors.value(QStringLiteral("accent")).toString();
    const bool floatingSidebar = (preset == QStringLiteral("apple")
        || preset == QStringLiteral("pastel")
        || preset == QStringLiteral("jade")
        || preset == QStringLiteral("gallery_dark"));

    QString shadowStyle = QStringLiteral("none");
    QString shadowColor = QStringLiteral("#20000000");
    QString shadowHover = accent;
    if (preset == QStringLiteral("swiss")) {
        shadowStyle = QStringLiteral("hard");
        shadowColor = dark ? QStringLiteral("#55E7E2D8") : QStringLiteral("#18181B");
        shadowHover = QStringLiteral("#D9381E");
    } else if (preset == QStringLiteral("pastel")) {
        shadowStyle = QStringLiteral("soft");
        shadowColor = dark ? QStringLiteral("#38000000") : QStringLiteral("#16292524");
        shadowHover = dark ? QStringLiteral("#48000000") : QStringLiteral("#24292524");
    } else if (preset == QStringLiteral("gallery_dark")) {
        shadowStyle = QStringLiteral("soft");
        shadowColor = dark ? QStringLiteral("#48000000") : QStringLiteral("#180F172A");
        shadowHover = QStringLiteral("#30FF8A3D");
    } else if (preset == QStringLiteral("apple") || preset == QStringLiteral("amber") || preset == QStringLiteral("jade")) {
        shadowStyle = QStringLiteral("glow");
        shadowColor = dark ? QStringLiteral("#32000000") : QStringLiteral("#140F172A");
        shadowHover = accent;
    }

    QString topRimMode = QStringLiteral("none");
    if (preset == QStringLiteral("apple")) topRimMode = QStringLiteral("specular");
    else if (preset == QStringLiteral("jade")) topRimMode = QStringLiteral("gold");
    else if (preset == QStringLiteral("obsidian_pro")) topRimMode = QStringLiteral("metallic");
    else if (preset == QStringLiteral("amber")) topRimMode = QStringLiteral("amber");
    else if (preset == QStringLiteral("gallery_dark")) topRimMode = QStringLiteral("ribbon");

    const bool cornerReticles = (preset == QStringLiteral("amber") || preset == QStringLiteral("hardware_dot"));
    const bool monoMeta = (preset == QStringLiteral("swiss")
        || preset == QStringLiteral("amber")
        || preset == QStringLiteral("hardware_dot")
        || preset == QStringLiteral("obsidian_pro"));
    const bool squareIcons = (preset == QStringLiteral("swiss") || preset == QStringLiteral("hardware_dot"));

    QString canvasPattern = QStringLiteral("none");
    if (preset == QStringLiteral("apple")) canvasPattern = QStringLiteral("orbs");
    else if (preset == QStringLiteral("pastel")) canvasPattern = QStringLiteral("pastel_blobs");
    else if (preset == QStringLiteral("hardware_dot")) canvasPattern = QStringLiteral("dots");
    else if (preset == QStringLiteral("amber") || preset == QStringLiteral("obsidian_pro")) canvasPattern = QStringLiteral("grid");
    else if (preset == QStringLiteral("gallery_dark")) canvasPattern = QStringLiteral("spotlight");
    else if (preset == QStringLiteral("jade")) canvasPattern = QStringLiteral("jade_aura");
    else if (preset == QStringLiteral("swiss")) canvasPattern = QStringLiteral("paper_rule");

    QString buttonStyle = QStringLiteral("default");
    if (preset == QStringLiteral("swiss")) buttonStyle = QStringLiteral("brutalist");
    else if (preset == QStringLiteral("pastel")) buttonStyle = QStringLiteral("pill");
    else if (preset == QStringLiteral("hardware_dot") || preset == QStringLiteral("amber")) buttonStyle = QStringLiteral("hardware");
    else if (preset == QStringLiteral("jade") || preset == QStringLiteral("obsidian_pro")) buttonStyle = QStringLiteral("luxury");

    QString mastheadBadge;
    if (preset == QStringLiteral("swiss")) mastheadBadge = QStringLiteral("MIPO HUB // INDEX");
    else if (preset == QStringLiteral("amber")) mastheadBadge = QStringLiteral("MIPO HUB // MK-IV");
    else if (preset == QStringLiteral("hardware_dot")) mastheadBadge = QStringLiteral("MIPO HUB // MODULAR");
    else if (preset == QStringLiteral("jade")) mastheadBadge = QStringLiteral("MIPO HUB · JADE");

    QString heroGradStart = QStringLiteral("transparent");
    QString heroGradEnd = QStringLiteral("transparent");
    if (preset == QStringLiteral("pastel")) {
        heroGradStart = dark ? QStringLiteral("#22A78BFA") : QStringLiteral("#FFEFE6FF");
        heroGradEnd = dark ? QStringLiteral("#1CF472B6") : QStringLiteral("#FFFFF3E6");
    } else if (preset == QStringLiteral("classic")) {
        heroGradStart = dark ? QStringLiteral("#1A38BDF8") : QStringLiteral("#143D5AF1");
        heroGradEnd = dark ? QStringLiteral("#146366F1") : QStringLiteral("#1042C49E");
    } else if (preset == QStringLiteral("gallery_dark")) {
        heroGradStart = dark ? QStringLiteral("#1AFF8A3D") : QStringLiteral("#12EA580C");
        heroGradEnd = dark ? QStringLiteral("#1438BDF8") : QStringLiteral("#100284C7");
    } else if (preset == QStringLiteral("jade")) {
        heroGradStart = dark ? QStringLiteral("#1ED8BA7A") : QStringLiteral("#149A732A");
        heroGradEnd = dark ? QStringLiteral("#145EEAD4") : QStringLiteral("#100F766E");
    } else if (preset == QStringLiteral("amber")) {
        heroGradStart = dark ? QStringLiteral("#1AF59E0B") : QStringLiteral("#10B45309");
        heroGradEnd = dark ? QStringLiteral("#0CFB923C") : QStringLiteral("#08C2410C");
    } else if (preset == QStringLiteral("obsidian_pro")) {
        heroGradStart = dark ? QStringLiteral("#1A818CF8") : QStringLiteral("#124F46E5");
        heroGradEnd = dark ? QStringLiteral("#14EAB308") : QStringLiteral("#0EB45309");
    }

    return QVariantMap{
        {QStringLiteral("preset"), preset},
        {QStringLiteral("floatingSidebar"), floatingSidebar},
        {QStringLiteral("cardShadowStyle"), shadowStyle},
        {QStringLiteral("cardShadowColor"), shadowColor},
        {QStringLiteral("cardShadowHoverColor"), shadowHover},
        {QStringLiteral("cardTopRimMode"), topRimMode},
        {QStringLiteral("cardCornerReticles"), cornerReticles},
        {QStringLiteral("cardMonoMeta"), monoMeta},
        {QStringLiteral("cardSquareIcons"), squareIcons},
        {QStringLiteral("canvasPattern"), canvasPattern},
        {QStringLiteral("buttonStyle"), buttonStyle},
        {QStringLiteral("mastheadBadge"), mastheadBadge},
        {QStringLiteral("heroGradientStart"), heroGradStart},
        {QStringLiteral("heroGradientEnd"), heroGradEnd},
    };
}

} // namespace

ThemeManager::ThemeManager(QObject *parent) : QObject(parent) {
    QSettings settings;
    if (!settings.value(QStringLiteral("appearance/dockIslandStudioDefaultMigratedV3"), false).toBool()) {
        settings.setValue(QStringLiteral("appearance/theme"), QStringLiteral("dark"));
        settings.setValue(QStringLiteral("appearance/stylePreset"), QStringLiteral("apple_studio"));
        settings.setValue(QStringLiteral("appearance/homeLayout"), QStringLiteral("dock_island"));
        settings.setValue(QStringLiteral("appearance/sidebarCollapsed"), false);
        settings.setValue(QStringLiteral("appearance/liquidGlassDefaultMigratedV2"), true);
        settings.setValue(QStringLiteral("appearance/dockIslandStudioDefaultMigratedV3"), true);
    }

    m_mode = settings.value(QStringLiteral("appearance/theme"), QStringLiteral("dark")).toString();
    if (m_mode != QStringLiteral("system") && m_mode != QStringLiteral("light") && m_mode != QStringLiteral("dark"))
        m_mode = QStringLiteral("dark");

    m_stylePreset = settings.value(QStringLiteral("appearance/stylePreset"), QStringLiteral("apple_studio")).toString();
    if (!isValidPresetId(m_stylePreset)) {
        // Keep plugin preset id until registerPluginThemes() runs, or fallback smoothly in refresh().
        if (!m_stylePreset.startsWith(QStringLiteral("cyber_"))
            && !m_stylePreset.startsWith(QStringLiteral("plugin_"))
            && !m_stylePreset.startsWith(QStringLiteral("theme_"))) {
            m_stylePreset = QStringLiteral("apple_studio");
        }
    }

    m_homeLayout = settings.value(QStringLiteral("appearance/homeLayout"), QStringLiteral("dock_island")).toString();
    if (!isValidHomeLayout(m_homeLayout)) m_homeLayout = QStringLiteral("dock_island");

    m_sidebarCollapsed = settings.value(QStringLiteral("appearance/sidebarCollapsed"), false).toBool();
    m_showHomeBranchPulse = settings.value(QStringLiteral("appearance/showHomeBranchPulse"), true).toBool();

    m_startupPage = settings.value(QStringLiteral("appearance/startupPage"), QStringLiteral("platform.home")).toString();
    if (!isValidStartupPage(m_startupPage)) m_startupPage = QStringLiteral("platform.home");

    m_systemReducedMotion = systemPrefersReducedMotion();
    m_reducedMotionPreference = settings.value(QStringLiteral("accessibility/reducedMotion"), false).toBool();
    const qreal savedSpeed = settings.value(QStringLiteral("graph/rotationSpeed"), 1.0).toReal();
    m_graphRotationSpeed = qRound(qBound<qreal>(0.2, savedSpeed > 0.0 ? savedSpeed : 1.0, 3.0) * 100.0) / 100.0;
    observeSystemReducedMotion(this, [this](bool enabled) {
        if (m_systemReducedMotion == enabled) return;
        m_systemReducedMotion = enabled;
        refresh();
    });
    connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this,
            [this](Qt::ColorScheme) { refresh(); });
    qGuiApp->installEventFilter(this);
    refresh();
}

bool ThemeManager::eventFilter(QObject *watched, QEvent *event) {
    if (watched == qGuiApp && event->type() == QEvent::ApplicationPaletteChange) refresh();
    return QObject::eventFilter(watched, event);
}

void ThemeManager::setMode(const QString &mode) {
    if (mode != QStringLiteral("system") && mode != QStringLiteral("light") && mode != QStringLiteral("dark"))
        return;
    if (m_mode == mode) return;
    m_mode = mode;
    QSettings().setValue(QStringLiteral("appearance/theme"), m_mode);
    refresh();
}

void ThemeManager::setStylePreset(const QString &preset) {
    if (!isValidPresetId(preset) || m_stylePreset == preset) return;
    m_stylePreset = preset;
    QSettings().setValue(QStringLiteral("appearance/stylePreset"), m_stylePreset);
    refresh();
}

void ThemeManager::applyStylePreset(const QString &preset) {
    if (!isValidPresetId(preset)) return;
    QString targetMode = m_mode;
    if (preset == QStringLiteral("swiss") || preset == QStringLiteral("pastel")) {
        targetMode = QStringLiteral("light");
    } else if (preset == QStringLiteral("apple")
               || preset == QStringLiteral("obsidian_pro")
               || preset == QStringLiteral("hardware_dot")
               || preset == QStringLiteral("gallery_dark")
               || preset == QStringLiteral("amber")
               || preset == QStringLiteral("jade")) {
        targetMode = QStringLiteral("dark");
    }
    const bool modeChanged = (m_mode != targetMode);
    const bool presetChanged = (m_stylePreset != preset);
    if (!modeChanged && !presetChanged) return;
    m_mode = targetMode;
    m_stylePreset = preset;
    QSettings settings;
    settings.setValue(QStringLiteral("appearance/theme"), m_mode);
    settings.setValue(QStringLiteral("appearance/stylePreset"), m_stylePreset);
    refresh();
}

bool ThemeManager::usesLeftRail() const {
    return m_homeLayout != QStringLiteral("top_daily")
        && m_homeLayout != QStringLiteral("dock_island")
        && m_homeLayout != QStringLiteral("command_hub");
}

void ThemeManager::setHomeLayout(const QString &layout) {
    if (!isValidHomeLayout(layout) || m_homeLayout == layout) return;
    m_homeLayout = layout;
    QSettings().setValue(QStringLiteral("appearance/homeLayout"), m_homeLayout);
    emit themeChanged();
}

void ThemeManager::setSidebarCollapsed(bool collapsed) {
    if (m_sidebarCollapsed == collapsed) return;
    m_sidebarCollapsed = collapsed;
    QSettings().setValue(QStringLiteral("appearance/sidebarCollapsed"), m_sidebarCollapsed);
    emit themeChanged();
}

void ThemeManager::setShowHomeBranchPulse(bool visible) {
    if (m_showHomeBranchPulse == visible) return;
    m_showHomeBranchPulse = visible;
    QSettings().setValue(QStringLiteral("appearance/showHomeBranchPulse"), m_showHomeBranchPulse);
    emit themeChanged();
}

void ThemeManager::setStartupPage(const QString &page) {
    if (!isValidStartupPage(page) || m_startupPage == page) return;
    m_startupPage = page;
    QSettings().setValue(QStringLiteral("appearance/startupPage"), m_startupPage);
    emit themeChanged();
}

void ThemeManager::setReducedMotionPreference(bool enabled) {
    if (m_reducedMotionPreference == enabled) return;
    m_reducedMotionPreference = enabled;
    QSettings().setValue(QStringLiteral("accessibility/reducedMotion"), enabled);
    refresh();
}

void ThemeManager::setGraphRotationSpeed(qreal speed) {
    const qreal clamped = qRound(qBound<qreal>(0.2, speed, 3.0) * 100.0) / 100.0;
    if (qFuzzyCompare(m_graphRotationSpeed, clamped)) return;
    m_graphRotationSpeed = clamped;
    QSettings().setValue(QStringLiteral("graph/rotationSpeed"), m_graphRotationSpeed);
    refresh();
}

void ThemeManager::resetAppearanceDefaults() {
    QSettings settings;
    m_mode = QStringLiteral("dark");
    m_stylePreset = QStringLiteral("apple_studio");
    m_homeLayout = QStringLiteral("dock_island");
    m_sidebarCollapsed = false;
    m_showHomeBranchPulse = true;
    m_startupPage = QStringLiteral("platform.home");
    settings.setValue(QStringLiteral("appearance/theme"), m_mode);
    settings.setValue(QStringLiteral("appearance/stylePreset"), m_stylePreset);
    settings.setValue(QStringLiteral("appearance/homeLayout"), m_homeLayout);
    settings.setValue(QStringLiteral("appearance/sidebarCollapsed"), m_sidebarCollapsed);
    settings.setValue(QStringLiteral("appearance/showHomeBranchPulse"), m_showHomeBranchPulse);
    settings.setValue(QStringLiteral("appearance/startupPage"), m_startupPage);
    refresh();
    emit themeChanged();
}

QString ThemeManager::graphKindColor(const QString &kind) const {
    QString normalized = kind.trimmed().toLower();
    if (normalized == QStringLiteral("case")) normalized = QStringLiteral("task");
    else if (normalized == QStringLiteral("handoff")) normalized = QStringLiteral("workflow");
    else if (normalized == QStringLiteral("fact") || normalized == QStringLiteral("decision")
             || normalized == QStringLiteral("preference")) normalized = QStringLiteral("knowledge");
    if (!m_graphTokens.contains(normalized)) normalized = QStringLiteral("unknown");
    return m_graphTokens.value(normalized, m_graphTokens.value(QStringLiteral("unknown"))).toString();
}

bool ThemeManager::isValidPresetId(const QString &preset) const {
    if (isValidStylePreset(preset)) return true;
    for (const QVariant &v : m_pluginThemes) {
        if (v.toMap().value(QStringLiteral("id")).toString() == preset) {
            return true;
        }
    }
    return false;
}

void ThemeManager::registerPluginThemes(const QVariantList &themes) {
    if (m_pluginThemes == themes) return;
    m_pluginThemes = themes;
    if (!isValidPresetId(m_stylePreset)) {
        m_stylePreset = QStringLiteral("apple_studio");
        QSettings().setValue(QStringLiteral("appearance/stylePreset"), m_stylePreset);
    }
    refresh();
    emit themeChanged();
}

void ThemeManager::refresh() {
    bool dark = m_dark;
    if (m_mode == QStringLiteral("light")) dark = false;
    else if (m_mode == QStringLiteral("dark")) dark = true;
    else {
        const Qt::ColorScheme scheme = QGuiApplication::styleHints()->colorScheme();
        if (scheme == Qt::ColorScheme::Dark) dark = true;
        else if (scheme == Qt::ColorScheme::Light) dark = false;
        else dark = QGuiApplication::palette().color(QPalette::Window).lightness() < 128;
    }
    const bool reducedMotion = m_systemReducedMotion || m_reducedMotionPreference;

    QVariantMap matchedPluginTheme;
    for (const QVariant &v : m_pluginThemes) {
        const QVariantMap tm = v.toMap();
        if (tm.value(QStringLiteral("id")).toString() == m_stylePreset) {
            matchedPluginTheme = tm;
            break;
        }
    }

    const QString effectiveBase = (!matchedPluginTheme.isEmpty() || !isValidStylePreset(m_stylePreset))
        ? QStringLiteral("apple")
        : m_stylePreset;
    QVariantMap next = makePresetColors(effectiveBase, dark);
    QVariantMap nextStyleTokens = makeStyleTokens(effectiveBase, dark, next);

    int nextCardRadius = 10;
    int nextButtonRadius = 7;
    qreal nextCardBorderWidth = 1.0;
    if (!matchedPluginTheme.isEmpty()) {
        const QVariantMap modePalette = matchedPluginTheme.value(dark ? QStringLiteral("dark") : QStringLiteral("light")).toMap();
        for (auto it = modePalette.cbegin(); it != modePalette.cend(); ++it) {
            if (!it.value().toString().isEmpty()) {
                next.insert(it.key(), it.value());
            }
        }
        nextStyleTokens = makeStyleTokens(effectiveBase, dark, next);
        const QVariantMap st = matchedPluginTheme.value(QStringLiteral("styleTokens")).toMap();
        for (auto it = st.cbegin(); it != st.cend(); ++it) {
            nextStyleTokens.insert(it.key(), it.value());
        }
        nextCardRadius = st.value(QStringLiteral("cardRadius"), 14).toInt();
        nextButtonRadius = st.value(QStringLiteral("buttonRadius"), 10).toInt();
    } else if (m_stylePreset == QStringLiteral("apple")) {
        nextCardRadius = 16;
        nextButtonRadius = 10;
    } else if (m_stylePreset == QStringLiteral("gallery_dark")) {
        nextCardRadius = 18;
        nextButtonRadius = 11;
    } else if (m_stylePreset == QStringLiteral("jade")) {
        nextCardRadius = 16;
        nextButtonRadius = 10;
    } else if (m_stylePreset == QStringLiteral("apple_studio")) {
        nextCardRadius = 12;
        nextButtonRadius = 8;
    } else if (m_stylePreset == QStringLiteral("obsidian_pro")) {
        nextCardRadius = 8;
        nextButtonRadius = 6;
    } else if (m_stylePreset == QStringLiteral("hardware_dot")) {
        nextCardRadius = 4;
        nextButtonRadius = 3;
        nextCardBorderWidth = 1.2;
    } else if (m_stylePreset == QStringLiteral("swiss")) {
        nextCardRadius = 3;
        nextButtonRadius = 2;
        nextCardBorderWidth = 2.0;
    } else if (m_stylePreset == QStringLiteral("pastel")) {
        nextCardRadius = 20;
        nextButtonRadius = 16;
    } else if (m_stylePreset == QStringLiteral("amber")) {
        nextCardRadius = 8;
        nextButtonRadius = 5;
        nextCardBorderWidth = 1.2;
    }

    const qreal rotationSpeed = (dark ? 0.08 : 0.06) * m_graphRotationSpeed;
    const QVariantMap graph = makePresetGraphTokens(effectiveBase, next, dark, reducedMotion, rotationSpeed);

    if (m_dark == dark
        && m_colors == next
        && m_styleTokens == nextStyleTokens
        && m_graphTokens == graph
        && m_reducedMotion == reducedMotion
        && m_cardRadius == nextCardRadius
        && m_buttonRadius == nextButtonRadius
        && qFuzzyCompare(m_cardBorderWidth, nextCardBorderWidth)) {
        return;
    }

    m_dark = dark;
    m_colors = next;
    m_styleTokens = nextStyleTokens;
    m_graphTokens = graph;
    m_reducedMotion = reducedMotion;
    m_cardRadius = nextCardRadius;
    m_buttonRadius = nextButtonRadius;
    m_cardBorderWidth = nextCardBorderWidth;
    emit themeChanged();
}
