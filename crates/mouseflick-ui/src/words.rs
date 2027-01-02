//! What the settings window says, in English, Traditional and Simplified
//! Chinese. A text missing in one language does not compile.

use mouseflick_core::i18n::Language;

use crate::Labels;

macro_rules! words {
    ($($name:ident: $en:literal, $tw:literal, $cn:literal;)*) => {
        /// Texts Rust code puts together. `{}` stands for a value, see
        /// [`fill`](mouseflick_core::i18n::fill).
        #[derive(Debug)]
        pub struct Words {
            $(pub $name: &'static str,)*
        }
        static EN: Words = Words { $($name: $en,)* };
        static ZH_TW: Words = Words { $($name: $tw,)* };
        static ZH_CN: Words = Words { $($name: $cn,)* };
        #[cfg(test)]
        const ALL: &[(&str, [&str; 3])] = &[$((stringify!($name), [$en, $tw, $cn]),)*];
    };
}

macro_rules! labels {
    ($($name:ident: $en:literal, $tw:literal, $cn:literal;)*) => {
        /// The texts that stay as they are, for the `.slint` files.
        pub fn labels(language: Language) -> Labels {
            Labels { $($name: language.pick([$en, $tw, $cn]).into(),)* }
        }
    };
}

pub fn words(language: Language) -> &'static Words {
    language.pick([&EN, &ZH_TW, &ZH_CN])
}

labels! {
    window: "MouseFlick settings", "MouseFlick 設定", "MouseFlick 设置";
    overview: "Overview", "總覽", "概览";
    actions: "Gesture actions", "手勢指令", "手势指令";
    library: "Gestures", "手勢庫", "手势库";
    commands: "Commands", "指令庫", "指令库";
    new_command_button: "New command", "新增指令", "新建指令";
    copy_command: "Make a copy of my own", "複製成我的指令", "复制成我的指令";
    delete_command: "Delete", "刪除", "删除";
    command_steps: "Steps", "步驟", "步骤";
    col_gesture: "Gesture", "手勢", "手势";
    col_command: "Command", "指令", "指令";
    col_uses: "Uses", "次數", "次数";
    settings: "Settings", "設定", "设置";
    preferences: "Preferences", "偏好設定", "偏好";
    about: "About", "關於", "关于";
    undo: "Undo", "復原", "撤销";
    redo: "Redo", "重做", "重做";

    pause: "Pause", "暫停", "暂停";
    resume: "Resume", "繼續", "继续";
    fired_before: "In all", "一共執行", "一共执行";
    fired_after: "gestures", "次手勢", "次手势";
    most_used: "Used most", "最常用", "最常用";
    none_used: "Draw a few gestures and the ones you use most show up here.",
        "畫幾個手勢之後，最常用的會出現在這裡", "画几个手势之后，最常用的会显示在这里";
    speed: "Pointer speed", "滑鼠指標速度", "鼠标指针速度";
    slower: "Slower", "慢一點", "慢一点";
    faster: "Faster", "快一點", "快一点";
    try_it: "Try it", "試一試", "试一试";

    search_actions: "Search", "搜尋動作", "搜索动作";
    new_action: "New action", "新增動作", "新建动作";
    program_settings: "Program settings", "程式設定", "程序设置";
    no_actions: "No actions here yet. Add one with the + above.", "這裡還沒有動作，按上面的＋新增一個",
        "这里还没有动作，点上面的＋新建一个";
    nothing_found: "Nothing found", "找不到符合的項目", "没有找到";
    list_hint: "Click the gesture or the command to change it, right-click for more",
        "點手勢或指令就能換，按右鍵有更多選項", "点手势或指令就能换，右键有更多";
    toggle: "Switch on or off:", "啟用或停用", "启用或停用";
    rename: "Rename", "重新命名", "改名";
    record: "Record", "錄製", "录制";
    press_keys: "Press the keys…", "請按下按鍵…", "请按下按键…";
    pick_action: "Pick an action on the left to see its gesture.", "在左邊選一個動作，這裡會顯示它的手勢",
        "在左边选一个动作，这里会显示它的手势";
    replay: "Show how it is drawn", "再播放一次畫法", "再演示一遍画法";
    redraw: "Redraw", "重新畫", "重新画";
    from_list: "Pick from a list", "從清單選", "从列表选";
    cancel: "Cancel", "取消", "取消";
    back: "Back", "返回", "返回";
    add_command: "Add a step", "新增一步", "加一步";
    browse: "Browse…", "瀏覽…", "浏览…";
    move_up: "Move up", "上移", "上移";
    move_down: "Move down", "下移", "下移";
    remove: "Remove", "移除", "移除";

    pick_gesture_title: "Pick a gesture", "選一個手勢", "选一个手势";
    pick_command_title: "What should it do?", "要做什麼？", "要做什么？";
    draw_new: "Draw one", "自己畫一個", "自己画一个";
    record_keys: "Record keys", "錄製快速鍵", "录制快捷键";
    custom: "Custom…", "自訂…", "自定义…";
    close: "Close", "關閉", "关闭";
    search_commands: "Search commands", "搜尋指令", "搜索指令";
    command_does: "Does", "做什麼", "做什么";
    command_how: "How", "怎麼做", "怎么做";
    command_hint: "To run it with a gesture, pair the two in Gesture actions.",
        "要用手勢執行它，到「手勢指令」裡配一個手勢。", "要用手势执行它，到“手势指令”里配一个手势。";
    gesture_hint: "To make it do something, pair it with a command in Gesture actions.",
        "要讓它做事，到「手勢指令」裡配一條指令。", "要让它做事，到“手势指令”里配一条指令。";
    no_gesture_yet: "Pick a gesture", "選手勢", "选手势";
    search_gestures: "Search", "搜尋手勢", "搜索手势";
    new_gesture: "New gesture", "新增手勢", "新建手势";
    samples: "Learned strokes", "學過的筆畫", "学过的笔画";
    learn: "Learn this stroke", "學習這一筆", "学习这一笔";

    tagline: "Mouse gestures for Windows, small and steady", "輕巧、穩定的 Windows 滑鼠手勢",
        "小巧、稳定的 Windows 鼠标手势";
    check_updates: "Check for updates", "檢查更新", "检查更新";
    open_page: "Open the download page", "開啟下載頁面", "打开下载页";
}

words! {
    // The overview.
    k_edit: "Editing", "編輯", "编辑";
    k_window: "Windows", "視窗", "窗口";
    k_browser: "Browser", "瀏覽器", "浏览器";
    k_system: "System", "系統", "系统";
    k_media: "Media", "媒體", "媒体";
    k_open: "Open", "開啟", "打开";
    k_own: "MouseFlick", "MouseFlick", "MouseFlick";
    k_mine: "My commands", "我的指令", "我的指令";
    k_used: "In gesture actions", "手勢指令裡的", "手势指令里的";
    new_command: "New command", "新指令", "新指令";
    taken_from: "Moved {} here from “{}”", "已把 {} 從「{}」移過來", "已把 {} 从“{}”移过来";
    command_set: "{} now does “{}”", "{} 改成「{}」", "{} 改成“{}”";
    running: "Running", "執行中", "运行中";
    paused: "Paused", "已暫停", "已暂停";
    stopped: "Not running", "未執行", "没有运行";
    hung: "Stuck", "沒有回應", "没有响应";
    running_hint: "Hold the {} and draw", "按住{}畫手勢", "按住{}画手势";
    paused_hint: "Gestures do nothing until you resume", "繼續之前，畫手勢沒有作用", "继续之前，画手势不起作用";
    hung_hint: "It will be restarted in a moment", "稍後會自動重新啟動", "稍后会自动重新启动";
    stopped_hint: "Start MouseFlick to use gestures", "啟動 MouseFlick 才能使用手勢", "启动 MouseFlick 后才能用手势";
    speed_remembered: "{}, remembered", "{}，已記住", "{}，已记住";
    speed_new: "New mouse: set it once and it is remembered", "第一次見到這隻滑鼠，調好就會記住", "第一次见到这只鼠标，调好就记住";
    speed_shared: "The same as in Windows settings", "和 Windows 設定同步", "和 Windows 设置同步";
    speed_remote: "Connected remotely: set it on the computer in front of you", "遠端連線中，請在你手邊的電腦上調整",
        "远程连接中，请在你手边的电脑上调";
    built_in: "Built-in touchpad", "內建觸控板", "自带的触控板";
    mouse_n: "Mouse {}", "滑鼠 {}", "鼠标 {}";
    try_none: "{}: no action uses it", "{}：沒有動作使用這個手勢", "{}：没有动作用这个手势";
    try_click: "Too short: a click", "太短了，算按一下", "太短了，算一次点击";
    try_match: "{} → {}", "{} → {}", "{} → {}";

    // Buttons.
    left_button: "left button", "左鍵", "左键";
    right_button: "right button", "右鍵", "右键";
    middle_button: "middle button", "中鍵", "中键";
    x1_button: "back button", "側鍵 1", "侧键 1";
    x2_button: "forward button", "側鍵 2", "侧键 2";

    // Gestures.
    up: "Up", "上", "上";
    down: "Down", "下", "下";
    left: "Left", "左", "左";
    right: "Right", "右", "右";
    up_right: "Up-right", "右上", "右上";
    down_left: "Down-left", "左下", "左下";
    up_left: "Up-left", "左上", "左上";
    down_right: "Down-right", "右下", "右下";
    reversed: "{} backwards", "反寫 {}", "反写 {}";
    wheel_up: "Wheel up", "滾輪向上", "滚轮向上";
    wheel_down: "Wheel down", "滾輪向下", "滚轮向下";
    click_of: "Click the {}", "按{}", "点{}";
    how_wheel_up: "Hold the {} and turn the wheel up", "按住{}，向上滾滾輪", "按住{}，向上滚滚轮";
    how_wheel_down: "Hold the {} and turn the wheel down", "按住{}，向下滾滾輪", "按住{}，向下滚滚轮";
    how_click: "Hold the {} and click the {}", "按住{}，再按{}", "按住{}，再点{}";
    how_letter: "Hold the {} and write {}", "按住{}，寫一個 {}", "按住{}，写一个 {}";
    how_reversed: "Hold the {} and write {} from its end", "按住{}，反著寫一個 {}", "按住{}，反着写一个 {}";
    how_lines: "Hold the {} and draw {}", "按住{}，{}劃", "按住{}，{}划";
    first_leg: "{}", "往{}", "往{}";
    next_leg: ", then {}", "，再往{}", "，再往{}";
    how_shape: "Hold the {} and draw the shape as taught", "按住{}，照學過的樣子畫", "按住{}，照学过的样子画";
    unknown_gesture: "“{}” cannot be told when drawn yet: teach it on the Gestures page",
        "還認不出手勢「{}」，請在手勢庫裡教它", "还认不出手势“{}”，请在手势库里教会它";
    no_gesture: "No gesture yet", "還沒有手勢", "还没有手势";
    no_gesture_hint: "This action has no gesture yet, so it never runs", "還沒有手勢，所以不會執行", "还没有手势，所以不会执行";
    taken_first: "“{}” uses the same gesture but comes later, so it never runs", "「{}」也用這個手勢，但排在後面，不會執行",
        "“{}”也用这个手势，但排在后面，不会执行";
    taken_later: "“{}” uses the same gesture and comes first, so this one never runs",
        "「{}」也用這個手勢而且排在前面，所以這個不會執行", "“{}”也用这个手势，而且排在前面，所以这个不会执行";
    hides_global: "Here it takes the place of the global “{}”", "在這個程式裡會取代全域的「{}」", "在这个程序里代替全局的“{}”";

    // The facts about an action.
    fact_how: "How", "畫法", "画法";
    fact_does: "Does", "作用", "作用";
    fact_note: "Note", "狀態", "状态";
    is_off: "Switched off: drawing it does nothing", "已停用，畫了也不會執行", "已停用，画了也不会执行";
    uses: "Used {} times", "用過 {} 次", "用过 {} 次";
    redraw_hint: "Hold the {} and draw the new gesture here", "在這裡按住{}，畫出新的手勢", "在这里按住{}，画出新的手势";
    add_hint: "Hold the {} and draw another gesture for it", "在這裡按住{}，再畫一個手勢", "在这里按住{}，再画一个手势";
    try_hint: "Draw a gesture here with the {}; nothing is run", "在這裡按住{}畫一個手勢，不會真的執行",
        "在这里按住{}画一个手势，不会真的执行";
    too_short: "That was too short. Try again, a little bigger.", "畫得太短了，再畫大一點試試", "画得太短了，再画大一点试试";

    // Scopes and programs.
    everywhere: "Everywhere", "全域動作", "全局动作";
    scope_off: "{} (gestures off)", "{}（手勢已關閉）", "{}（手势已关）";
    add_program: "Add a program…", "新增程式…", "添加程序…";
    new_program: "New program", "新程式", "新程序";
    program_name: "Name", "名稱", "名字";
    program_off: "No gestures in this program", "在這個程式裡停用手勢", "在这个程序里停用手势";
    program_off_hint: "The right button works there as if MouseFlick was not running", "右鍵會像沒有 MouseFlick 時一樣",
        "右键会像没有 MouseFlick 时一样";
    program_global: "Global actions work here, too", "同時使用全域動作", "同时使用全局动作";
    program_global_hint: "Its own actions come first", "這個程式自己的動作優先", "这个程序自己的动作优先";
    known_by: "Recognized by", "辨識方式", "怎么认出它";
    rule_exe: "Program file", "程式檔案", "程序文件";
    rule_class: "Window class", "視窗類別", "窗口类名";
    rule_title: "Window title", "視窗標題", "窗口标题";
    rule_pattern: "Use * and ? as wildcards", "可用萬用字元 * 和 ?", "可以用通配符 * 和 ?";
    rule_value: "Is", "是", "是";
    no_rules: "Nothing recognizes this program yet. Pick one of its windows, or add a rule.",
        "還認不出這個程式：請指定它的視窗，或新增一條規則", "还认不出这个程序：拾取它的一个窗口，或者加一条规则";
    program_order: "Order", "順序", "顺序";
    program_order_hint: "When several programs fit a window, the first one's actions win",
        "一個視窗同時符合幾個程式時，排在前面的優先", "一个窗口同时符合几个程序时，排在前面的优先";
    program_delete: "Delete this program and its actions", "刪除這個程式和它的動作", "删除这个程序和它的动作";
    picking: "Point at a window of the program… {}", "請把指標移到那個程式的視窗上… {}", "请把指针移到那个程序的窗口上… {}";
    picked: "Found {}", "找到 {}", "找到 {}";
    picked_none: "No program found there", "那裡沒有找到程式", "那里没有找到程序";

    // The menu of an action.
    menu_record: "Record keys", "錄製按鍵", "录制按键";
    menu_redraw: "Redraw the gesture", "重新畫手勢", "重新画手势";
    menu_add: "Add another gesture", "再加一個手勢", "再加一个手势";
    menu_unbind: "Remove this gesture", "移除這個手勢", "去掉这个手势";
    menu_commands: "Change what it does…", "改成做別的事…", "换成别的命令…";
    cut: "Cut", "剪下", "剪切";
    copy: "Copy", "複製", "复制";
    paste: "Paste", "貼上", "粘贴";
    turn_on: "Switch on", "啟用", "启用";
    turn_off: "Switch off", "停用", "停用";
    delete: "Delete", "刪除", "删除";
    new_action: "New action", "新動作", "新动作";
    no_keys: "No keys yet", "還沒設按鍵", "还没设按键";
    deleted: "Deleted “{}”", "已刪除「{}」", "已删除“{}”";
    copied: "Copied “{}”", "已複製「{}」", "已复制“{}”";
    rebound: "The gesture is now {}", "手勢已改成 {}", "手势已改成 {}";

    // Commands.
    c_keys: "Press keys", "按鍵", "按键";
    c_text: "Type text", "輸入文字", "输入文字";
    c_mouse: "Use the mouse", "滑鼠", "鼠标";
    c_run: "Open something", "開啟程式或檔案", "打开程序或文件";
    c_browser: "Open the browser", "開啟瀏覽器", "打开浏览器";
    c_mail: "Open the mail program", "開啟郵件程式", "打开邮件程序";
    c_window: "Change the window", "調整視窗", "调整窗口";
    c_activate: "Switch to a window", "切換到某個視窗", "切到某个窗口";
    c_message: "Send a window message", "傳送視窗訊息", "发送窗口消息";
    c_osd: "Show text on the screen", "在螢幕上顯示文字", "在屏幕上显示文字";
    c_box: "Show a message", "顯示訊息方塊", "弹出消息框";
    c_confirm: "Ask before going on", "先詢問再繼續", "先询问再继续";
    c_sound: "Play a sound", "播放聲音", "播放声音";
    c_delay: "Wait", "等待", "等一会儿";
    c_monitor: "Turn the screen off", "關閉螢幕", "关闭屏幕";
    c_control: "Control MouseFlick", "控制 MouseFlick", "控制 MouseFlick";
    g_input: "Keyboard and mouse", "鍵盤和滑鼠", "键盘和鼠标";
    g_open: "Open", "開啟", "打开";
    g_window: "Windows", "視窗", "窗口";
    g_tell: "Messages", "提示", "提示";
    g_system: "Other", "其他", "其他";

    w_toggle_max: "Maximize or restore", "最大化/還原", "最大化/还原";
    w_max: "Maximize", "最大化", "最大化";
    w_min: "Minimize", "最小化", "最小化";
    w_restore: "Restore", "還原", "还原";
    w_close: "Close", "關閉", "关闭";
    w_topmost: "Keep on top, or stop", "置頂/取消置頂", "置顶/取消置顶";
    w_tile: "Fill part of the screen", "占螢幕的一部分", "占屏幕的一部分";
    w_move: "Move to a place", "移到指定位置", "移到指定位置";
    w_resize: "Set the size", "調整為指定大小", "调成指定大小";
    w_next: "To the next monitor", "移到下一個螢幕", "移到下一个显示器";
    w_prev: "To the previous monitor", "移到上一個螢幕", "移到上一个显示器";
    w_primary: "To the main monitor", "移到主螢幕", "移到主显示器";
    w_span: "Across all monitors", "跨越所有螢幕", "铺满所有显示器";

    m_click: "Click", "按一下", "点击";
    m_move: "Move the pointer", "移動指標", "移动指针";
    click_single: "Click", "按一下", "单击";
    click_double: "Double-click", "按兩下", "双击";
    click_down: "Press", "按下", "按下";
    click_up: "Release", "放開", "松开";
    anchor_start: "Where the gesture began", "手勢起點", "手势起点";
    anchor_end: "Where the gesture ended", "手勢終點", "手势终点";
    anchor_window: "Corner of the window", "視窗左上角", "窗口左上角";
    anchor_screen: "Place on the screen", "螢幕座標", "屏幕坐标";
    op_settings: "Open the settings", "開啟設定", "打开设置";
    op_learn: "Learn the last stroke", "學習上一筆", "学习上一笔";
    op_pause: "Pause gestures", "暫停手勢", "暂停手势";
    op_ignore: "Ignore the next press", "忽略下一次手勢", "忽略下一次手势";
    op_reload: "Reload the settings file", "重新載入設定檔", "重新加载配置";
    op_quit: "Quit", "結束", "退出";
    show_normal: "Normal", "一般", "普通";
    show_hidden: "Hidden", "隱藏", "隐藏";
    middle: "Middle", "中", "中";
    top: "Top", "上", "上";
    bottom: "Bottom", "下", "下";

    // The fields of commands.
    step: "Step {}", "第 {} 步", "第 {} 步";
    yes: "Yes", "是", "是";
    no: "No", "否", "否";
    pick_line: "Point at one of its windows", "指向它的一個視窗", "指向它的一个窗口";
    b_pick: "Pick", "拾取", "拾取";
    choose: "Choose", "選擇", "选择";
    rule_line: "Or add a rule", "或者加一條規則", "或者加一条规则";
    f_what: "Do", "做什麼", "做什么";
    f_keys: "Keys", "按鍵", "按键";
    f_keys_hint: "Such as Ctrl+Shift+T, or Ctrl+K Ctrl+C", "例如 Ctrl+Shift+T，或 Ctrl+K Ctrl+C", "例如 Ctrl+Shift+T，或 Ctrl+K Ctrl+C";
    f_text: "Text", "文字", "文字";
    f_text_hint: "\\n starts a new line, \\t is a tab", "\\n 換行，\\t 是 Tab", "\\n 换行，\\t 是 Tab";
    f_target: "What to open", "開啟什麼", "打开什么";
    f_target_hint: "Program, file, folder or web address", "程式、檔案、資料夾或網址", "程序、文件、文件夹或网址";
    f_args: "Arguments", "參數", "参数";
    f_dir: "Start in", "工作資料夾", "工作文件夹";
    f_optional: "Optional", "可不填", "可不填";
    f_show: "Window", "視窗", "窗口";
    f_operation: "Operation", "操作", "操作";
    f_share: "Share", "占多少", "占多少";
    f_x: "Across", "橫向位置", "横向位置";
    f_y: "Down", "縱向位置", "纵向位置";
    f_width: "Width", "寬度", "宽度";
    f_height: "Height", "高度", "高度";
    f_carry: "Take the pointer along", "指標一起移過去", "指针一起移过去";
    f_class: "Window class", "視窗類別", "窗口类名";
    f_title: "Window title", "視窗標題", "窗口标题";
    f_wait: "Wait for it up to", "最多等待", "最多等";
    f_post: "Do not wait for an answer", "不等視窗處理完", "不等窗口处理完";
    f_message: "Message", "訊息編號", "消息编号";
    f_duration: "Show for", "顯示多久", "显示多久";
    f_size: "Font size", "字級", "字号";
    f_font: "Font", "字型", "字体";
    f_font_hint: "As in Windows", "系統字型", "系统字体";
    f_color: "Colour", "顏色", "颜色";
    f_h_place: "Across", "水平位置", "水平位置";
    f_v_place: "Down", "垂直位置", "垂直位置";
    f_heading: "Title", "標題", "标题";
    f_file: "File", "檔案", "文件";
    f_button: "Button", "按鍵", "按键";
    f_click: "How", "怎麼按", "怎么点";
    f_to: "To", "移到", "移到";
    f_time: "Time", "時間", "时间";
    ms: "ms", "毫秒", "毫秒";
    px: "px", "像素", "像素";
    points: "pt", "點", "磅";
    blocks: "It does nothing. In a program, this keeps the global action away.",
        "不做任何事。放在程式裡，可以擋掉同一個手勢的全域動作", "什么都不做。放在某个程序里，可以挡掉同一个手势的全局动作";

    // What commands do, in a sentence.
    d_keys: "Presses {}; the program that gets it decides what happens", "按下 {}，由接收它的程式決定做什麼",
        "按下 {}，由接收它的程序决定做什么";
    d_tile: "Makes the window {} of the screen: of its width, or of its height on an upright one",
        "把視窗改成螢幕的 {}，橫向螢幕看寬度，直立螢幕看高度", "把窗口改成屏幕的 {}，横屏按宽度，竖屏按高度";
    d_toggle_max: "Maximizes the window; once more restores it", "最大化視窗，再來一次就還原", "最大化窗口，再来一次还原";
    d_topmost: "Keeps the window above others; once more stops that", "讓視窗維持在最上層，再來一次就取消",
        "让窗口总在最前面，再来一次取消";
    d_min: "Minimizes the window", "把視窗最小化", "把窗口最小化";
    d_type: "Types {}", "輸入 {}", "输入 {}";
    d_run: "Opens {}", "開啟 {}", "打开 {}";
    d_size: "Window {} × {}", "視窗 {}×{}", "窗口 {}×{}";
    d_move: "Window to {}, {}", "視窗移到 {}, {}", "窗口移到 {}, {}";
    d_part: "{} of the screen", "占螢幕 {}", "占屏幕 {}";
    d_switch: "Switches to {}", "切換到 {}", "切到 {}";
    d_show: "Shows {}", "顯示 {}", "显示 {}";
    d_ask: "Asks {}", "詢問 {}", "询问 {}";
    d_play: "Plays {}", "播放 {}", "播放 {}";
    d_wait: "Waits {} ms", "等待 {} 毫秒", "等 {} 毫秒";
    d_send: "Sends message {}", "傳送訊息 {}", "发送消息 {}";
    d_pointer: "Pointer: {}", "指標：{}", "指针：{}";
    d_mouse: "{}: {}", "{}{}", "{}{}";
    d_quoted: "“{}”", "「{}」", "“{}”";
    d_then: "{}, then {}", "{}，然後{}", "{}，然后{}";
    d_more: "{} and {} more", "{}，等 {} 步", "{}，等 {} 步";
    d_nothing: "Nothing: the gesture is blocked here", "不做任何事：擋掉這個手勢", "什么都不做：挡掉这个手势";

    // Problems.
    p_keys: "No keys yet: record them, or type them", "還沒有按鍵：錄製或直接輸入", "还没有按键：录制，或者直接输入";
    p_unknown_key: "There is no key “{}”", "沒有「{}」這個按鍵", "没有“{}”这个按键";
    p_not_modifier: "Only Ctrl, Alt, Shift and Win go before a +, not “{}”", "＋ 前面只能是 Ctrl、Alt、Shift、Win，不能是「{}」",
        "＋ 前面只能是 Ctrl、Alt、Shift、Win，不能是“{}”";
    p_text: "No text yet", "還沒有填文字", "还没有填文字";
    p_run: "Nothing to open yet", "還沒有填要開啟什麼", "还没有填要打开什么";
    p_window: "Needs a window class or title", "需要視窗類別或標題", "要填窗口类名或标题";
    p_sound: "No sound file yet", "還沒有選聲音檔", "还没有选声音文件";
    p_size: "Width and height must be above 0", "寬度和高度都要大於 0", "宽和高都要大于 0";
    p_number: "A number from {} to {}", "請填 {} 到 {} 之間的數字", "请填 {} 到 {} 之间的数字";
    p_color: "A colour such as #2B7FFF", "請填顏色，例如 #2B7FFF", "请填颜色，例如 #2B7FFF";

    // The library.
    l_lines: "Lines", "方向", "方向";
    l_diagonals: "Diagonals", "斜線", "斜线";
    l_letters: "Letters", "字母", "字母";
    l_digits: "Digits", "數字", "数字";
    l_own: "Yours", "自己的手勢", "自己的手势";
    l_buttons: "Wheel and buttons", "滾輪和按鍵", "滚轮和按键";
    l_by_lines: "Told by its directions, so there is nothing to learn", "依方向辨識，不需要學習", "按方向认，不用学习";
    l_by_button: "Made with the mouse buttons, so there is nothing to draw", "用滑鼠按鍵操作，不需要畫",
        "用鼠标按键操作，不用画";
    l_by_shape: "Told by its shape; {} strokes learned", "依形狀辨識，學過 {} 筆", "按形状认，学过 {} 笔";
    l_untaught: "Not known yet: draw it below and press Learn", "還認不出來：在下面畫一遍，再按「學習這一筆」",
        "还认不出来：在下面画一遍，再点“学习这一笔”";
    l_draw: "Draw it here to see whether it is recognized", "在這裡畫一遍，看看認不認得出來", "在这里画一遍，看看认不认得出来";
    l_reads: "This reads as {}", "讀作 {}", "读作 {}";
    l_reads_right: "Recognized: {}", "認出來了：{}", "认出来了：{}";
    l_learned: "Learned. “{}” now knows this stroke.", "學會了，「{}」記住了這一筆", "学会了，“{}”记住了这一笔";
    l_codes: "StrokeIt codes", "StrokeIt 編碼", "StrokeIt 编码";
    l_alias: "Same as", "等同於", "等同于";
    l_alias_hint: "Another gesture's name", "另一個手勢的名稱", "另一个手势的名字";
    l_enabled: "Can be recognized", "啟用辨識", "启用识别";
    l_delete: "Delete this gesture", "刪除這個手勢", "删除这个手势";
    l_new: "New gesture", "新手勢", "新手势";
    l_taken: "There is a gesture of this name already", "已經有同名的手勢", "已经有同名的手势";

    // Preferences.
    s_drawing: "Drawing", "畫手勢", "画手势";
    s_trigger: "Button to hold", "按住哪個鍵", "按住哪个键";
    s_ignore: "Key that lets the button through", "按住這個鍵時不畫手勢", "按住这个键时不画手势";
    s_ignore_hint: "With it held, the button works as usual", "按住它時，滑鼠按鍵照常使用", "按住它时，鼠标按键照常使用";
    s_none: "None", "無", "无";
    s_threshold: "Starts after moving", "移動多遠才算手勢", "移动多远才算手势";
    s_timeout: "Cancel after holding still for", "停住多久就取消", "停住多久就取消";
    s_timeout_hint: "0 never cancels", "填 0 就不會取消", "填 0 就不取消";
    s_recognizer: "Recognition", "辨識方式", "识别方式";
    s_recognizer_hint: "Relaxed forgives tilted lines and scrawled letters", "寬鬆：線條歪一點、字母潦草也認得",
        "宽松：线条歪一点、字母潦草也认得";
    s_relaxed: "Relaxed", "寬鬆", "宽松";
    s_strict: "Strict", "嚴格", "严格";
    s_exclusive: "Only in the programs I added", "只在新增的程式裡使用", "只在添加过的程序里使用";
    s_look: "Look", "外觀", "外观";
    s_appearance: "Colours", "色彩", "主题";
    s_light: "Light", "淺色", "浅色";
    s_dark: "Dark", "深色", "深色";
    s_screen: "On the screen", "畫面顯示", "屏幕显示";
    s_trail: "Show the trail", "顯示軌跡", "显示轨迹";
    s_trail_color: "Trail colour", "軌跡顏色", "轨迹颜色";
    s_trail_width: "Trail width", "軌跡粗細", "轨迹粗细";
    s_name: "Show the action's name", "顯示動作名稱", "显示动作名";
    s_unseen: "Keep the trail and name out of screenshots", "截圖時不拍進軌跡和動作名稱", "截图时不截进轨迹和动作名";
    s_unseen_hint: "Screen recordings leave them out too. Turn off to record a demo", "錄影也錄不到；要錄示範影片時關掉",
        "录屏也录不到；要录演示视频时关掉";
    s_learn: "Offer to teach unknown gestures", "畫出不認得的手勢時，詢問要不要學習", "画出不认得的手势时，问我要不要学习";
    s_windows: "Windows", "視窗", "窗口";
    s_tile_edge: "Put 1/3, 1/2, 2/3 and 3/4 windows against the nearer side", "1/3、1/2、2/3、3/4 視窗自動靠邊",
        "1/3、1/2、2/3、3/4 窗口自动靠边";
    s_tile_edge_hint: "Off: the left side stays put, or the top on a portrait screen. On: against the nearer side",
        "關閉時左邊位置不動，直立螢幕是上邊不動；開啟後離哪邊近就靠哪邊",
        "关掉时左边位置不动，竖屏是上边不动；打开后离哪边近就靠哪边";
    s_mouse: "Pointer speed", "滑鼠指標速度", "鼠标指针速度";
    s_remember: "Remember the speed of every mouse", "記住每隻滑鼠的速度", "记住每只鼠标的速度";
    s_remember_hint: "Set when you change to another mouse or the touchpad", "換滑鼠或改用觸控板時自動套用",
        "换鼠标或改用触控板时自动调好";
    s_mouse_hint: "Speed {}", "速度 {}", "速度 {}";
    s_mouse_unset: "No speed chosen yet", "還沒有調過速度", "还没有调过速度";
    s_in_use: "{}, in use", "{}，使用中", "{}，正在用";
    s_quick: "Faster clicks", "點擊更快", "点击更快";
    s_quick_clicks: "Left button clicks when pressed, not when let go", "左鍵按下就觸發，不等放開", "左键按下就触发，不等松手";
    s_quick_clicks_hint: "On links, buttons and menus. Hold Alt to drag one of them", "用在連結、按鈕和選單上；要拖曳它們時按住 Alt",
        "用在链接、按钮和菜单上；要拖动它们时按住 Alt";
    s_quick_except: "Except in windows whose title has", "視窗標題有這些字時除外", "窗口标题里有这些字时除外";
    s_quick_except_hint: "With commas in between. Names of programs work, too, such as game.exe", "用逗號隔開，也可以填程式名稱，例如 game.exe",
        "用逗号隔开，也可以填程序名，例如 game.exe";
    s_menus: "Keep Explorer's right-click menu ready", "檔案總管的右鍵選單隨時待命", "资源管理器的右键菜单随时待命";
    s_menus_hint: "The apps that add to it stay loaded, with about 3 MB each", "在選單裡加了指令的應用程式會一直載入著，每個約佔 3 MB",
        "往菜单里加了命令的应用会一直加载着，每个约占 3 MB";
    s_program: "Program", "程式", "程序";
    s_language: "Language", "語言", "语言";
    s_system: "As in Windows", "跟隨系統", "跟随系统";
    s_autostart: "Start with Windows", "開機時啟動", "开机启动";
    s_tray: "Icon in the tray", "在系統匣顯示圖示", "显示托盘图标";
    s_tray_hint: "Without it, start MouseFlick again to get here", "關掉後，再次執行 MouseFlick 就能開啟設定",
        "关掉以后，再次运行 MouseFlick 就能打开设置";
    s_log: "Keep a log of strokes", "記錄畫過的筆畫", "记录画过的笔画";
    s_log_hint: "In strokes.log on this computer, to look into mistakes", "存在這台電腦的 strokes.log，用來找出認錯的原因",
        "存在本机的 strokes.log，用来查认错的原因";
    s_files: "Settings file", "設定檔", "配置文件";
    s_import: "Import", "匯入", "导入";
    s_import_hint: "From StrokeIt (.sxp, .cfg, STROKES.BIN) or MouseFlick (.toml)", "StrokeIt 的 .sxp、.cfg、STROKES.BIN，或 MouseFlick 的 .toml",
        "StrokeIt 的 .sxp、.cfg、STROKES.BIN，或者 MouseFlick 的 .toml";
    s_export: "Export", "匯出", "导出";
    s_export_hint: "Everything, in one file", "全部設定存成一個檔案", "全部设置存成一个文件";
    s_folder: "Folder", "所在資料夾", "所在文件夹";
    s_restore: "Start over", "恢復預設值", "恢复默认";
    s_restore_hint: "Actions, programs, gestures and preferences; the old file is kept as config.toml.bak",
        "動作、程式、手勢和偏好設定，舊檔會另存為 config.toml.bak", "动作、程序、手势和偏好，旧文件会另存为 config.toml.bak";
    b_choose: "Choose…", "選擇檔案…", "选择文件…";
    b_save: "Save as…", "另存新檔…", "另存为…";
    b_open: "Open", "開啟", "打开";
    b_restore: "Restore…", "恢復…", "恢复…";
    b_move_up: "Move up", "上移", "上移";
    b_delete: "Delete", "刪除", "删除";

    // Dialogs and messages.
    import_title: "Import {}?", "匯入 {}？", "导入 {}？";
    import_found: "Found {} actions, {} programs and {} gestures.", "找到 {} 個動作、{} 個程式、{} 個手勢。",
        "找到 {} 个动作、{} 个程序、{} 个手势。";
    import_skipped: "{} steps have no equivalent and are left out.", "有 {} 個步驟無法轉換，會略過。", "有 {} 步没法转换，会跳过。";
    import_how: "Merging replaces what has the same name and keeps the rest. Replacing keeps only your preferences; the old file is kept as config.toml.bak.",
        "合併：同名的換成匯入的，其他保留。取代：只保留偏好設定，舊檔會另存為 config.toml.bak。",
        "合并：同名的换成导入的，其他保留。替换：只保留偏好，旧文件会另存为 config.toml.bak。";
    merge: "Merge", "合併", "合并";
    replace: "Replace", "取代", "替换";
    cancel: "Cancel", "取消", "取消";
    imported: "Imported", "匯入完成", "导入完成";
    import_failed: "Could not import it: {}", "無法匯入：{}", "导入失败：{}";
    exported: "Saved as {}", "已存成 {}", "已存为 {}";
    restore_title: "Start over?", "恢復預設值？", "恢复默认？";
    restore_text: "All actions, programs, gestures and preferences go back to what they were at first. The old file is kept as config.toml.bak.",
        "所有動作、程式、手勢和偏好設定都會回到最初的樣子，舊檔會另存為 config.toml.bak。",
        "所有动作、程序、手势和偏好都会回到最初的样子，旧文件会另存为 config.toml.bak。";
    restore: "Restore", "恢復", "恢复";
    restored: "Everything is as it was at first", "已恢復預設值", "已恢复默认";
    save_failed: "Could not save the settings: {}", "無法儲存設定：{}", "设置没能保存：{}";
    failed: "That did not work", "沒有成功", "没有成功";
    reloaded: "The settings file was changed elsewhere and has been read again", "設定檔在別處改過，已重新讀取",
        "配置文件在别处改过，已重新读取";
    damaged: "The settings file was damaged; this is the last good version", "設定檔有誤，目前顯示上一份正常的設定",
        "配置文件有误，现在显示的是上一份正常的配置";

    // Updates.
    update_hint: "Goes online only when you press it", "只有按了才會連線", "只有点了才联网";
    update_asking: "Asking GitHub…", "正在詢問 GitHub…", "正在问 GitHub…";
    update_none: "This is the newest version", "已經是最新版本", "已经是最新版";
    update_unpublished: "No version has been published yet", "目前還沒有發布任何版本", "还没有发布过版本";
    update_new: "Version {} is out", "有新版本 {}", "有新版本 {}";
    update_failed: "Could not check: {}", "無法檢查：{}", "没查到：{}";
}

/// What well-known key combinations do, for explaining an action.
const KNOWN_KEYS: &[(&str, [&str; 3])] = &[
    ("Ctrl+C", ["Copies what is selected", "複製選取的內容", "复制选中的内容"]),
    ("Ctrl+V", ["Pastes", "貼上", "粘贴"]),
    ("Ctrl+X", ["Cuts what is selected", "剪下選取的內容", "剪切选中的内容"]),
    ("Ctrl+Z", ["Undoes the last change", "復原上一步", "撤销上一步"]),
    ("Ctrl+Y", ["Does it again", "重做上一步", "重做上一步"]),
    ("Ctrl+A", ["Selects everything", "全選", "全选"]),
    ("Ctrl+S", ["Saves", "儲存", "保存"]),
    ("Ctrl+F", ["Searches in this page", "在目前的頁面裡尋找", "在当前页面里查找"]),
    ("Ctrl+T", ["Opens a new tab", "開啟新分頁", "新建一个标签页"]),
    ("Ctrl+W", ["Closes the tab", "關閉目前的分頁", "关闭当前标签页"]),
    ("Ctrl+F4", ["Closes the tab", "關閉目前的分頁", "关闭当前标签页"]),
    ("Ctrl+Shift+T", ["Opens the closed tab again", "重新開啟剛關閉的分頁", "重新打开刚关掉的标签页"]),
    ("Ctrl+/", ["Comments code in or out", "註解或取消註解程式碼", "注释或取消注释代码"]),
    ("Alt+F4", ["Closes the window", "關閉目前的視窗", "关闭当前窗口"]),
    ("Alt+Left", ["Goes back a page", "回到上一頁", "返回上一页"]),
    ("Alt+Right", ["Goes forward a page", "前往下一頁", "前进到下一页"]),
    ("Win+V", ["Opens the clipboard history", "開啟剪貼簿歷程記錄", "打开剪贴板历史"]),
    ("Win+Tab", ["Opens the task view", "開啟工作檢視", "打开任务视图"]),
    (
        "Win+D",
        [
            "Shows the desktop; once more brings everything back",
            "顯示桌面，再來一次就還原",
            "显示桌面，再来一次还原",
        ],
    ),
    ("Win+E", ["Opens File Explorer", "開啟檔案總管", "打开文件资源管理器"]),
    ("Win+L", ["Locks the computer", "鎖定電腦", "锁定电脑"]),
    ("Win+Shift+S", ["Takes a picture of part of the screen", "擷取部分畫面", "截取屏幕的一部分"]),
    (
        "Ctrl+Win+Right",
        ["Goes to the virtual desktop on the right", "切換到右邊的虛擬桌面", "切到右边的虚拟桌面"],
    ),
    (
        "Ctrl+Win+Left",
        ["Goes to the virtual desktop on the left", "切換到左邊的虛擬桌面", "切到左边的虚拟桌面"],
    ),
    ("PrintScreen", ["Takes a picture of the screen", "擷取畫面", "截图"]),
    ("Backspace", ["Deletes the character before", "刪除前一個字", "删掉前一个字"]),
    ("Delete", ["Deletes", "刪除", "删除"]),
    ("Enter", ["Enter", "Enter 鍵", "回车"]),
    ("F5", ["Loads the page again", "重新整理", "刷新"]),
    ("PageUp", ["Goes up a page", "向上翻一頁", "向上翻一页"]),
    ("PageDown", ["Goes down a page", "向下翻一頁", "向下翻一页"]),
];

/// What a key combination usually does.
pub fn known_keys(keys: &str, language: Language) -> Option<&'static str> {
    KNOWN_KEYS.iter().find(|(k, _)| *k == keys).map(|(_, texts)| language.pick(*texts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_take_the_same_values() {
        for (name, texts) in ALL {
            let counts = texts.map(|t| t.matches("{}").count());
            assert!(counts[0] == counts[1] && counts[1] == counts[2], "{name}");
        }
    }

    #[test]
    fn known_keys_are_written_as_the_program_writes_them() {
        for (keys, _) in KNOWN_KEYS {
            let steps = mouseflick_core::keys::parse(keys).unwrap();
            assert_eq!(mouseflick_core::keys::to_notation(&steps), *keys);
        }
    }
}
