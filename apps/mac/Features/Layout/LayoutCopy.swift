/// Hebrew chrome for saved layouts, restoration and the command palette.
public enum LayoutCopy {
    public static let paletteTitle = "לוח פקודות"
    public static let paletteSearch = "הקלדת פקודה או שם חלונית..."
    public static let paletteEmpty = "אין פקודה שמתאימה לחיפוש."
    public static let layoutsMenu = "פריסות"
    public static let beginnerPreset = "פריסת מתחילים"
    public static let professionalPreset = "פריסת מקצוענים"
    public static let saveCurrent = "שמירת הפריסה הנוכחית"
    public static let deleteLayout = "מחיקת פריסה שמורה"
    public static let goToPrefix = "מעבר אל"
    public static let switchPrefix = "החלפת פריסה"
    public static let savedPrefix = "פריסה שמורה"
    public static let savedLayoutDefaultName = "הפריסה שלי"
    public static func savedLayoutName(index: Int) -> String { "\(savedLayoutDefaultName) \(index)" }
    public static let sidebarToggle = "הצגת או הסתרת הסרגל הצדדי"
    public static let corruptState =
        "קובץ מצב החלונות פגום. הוא נשמר בצד בשם אחר והחלון נפתח בפריסת מתחילים. אפשר להמשיך לעבוד."

    public static var audited: [String] {
        [
            paletteTitle, paletteSearch, paletteEmpty, layoutsMenu, beginnerPreset, professionalPreset,
            saveCurrent, deleteLayout, goToPrefix, switchPrefix, savedPrefix, savedLayoutDefaultName,
            sidebarToggle, corruptState,
        ]
    }
}
