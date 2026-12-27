// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// All visible text. The same words as on the settings pages for KDE (src/kcm) and Windows (desktop/src/settings).
import GLib from 'gi://GLib';

const TEXTS = {
    zh: {
        looks: '外觀', reactions: '互動', compatibility: '相容性',
        acts: ['走路', '跑步', '揮掌', '拖曳', '打滾', '等待', '伸懶腰', '呼嚕', '頭暈', '喵', '坐下', '睡覺'],
        stage: '貓咪預覽', realSize: '實際大小', drag: '左右拖曳，讓貓咪轉身',
        dot: '中間點', cat: '貓咪',
        style: '畫風', styles: ['貼紙', '插畫', '無白點', '無鼻子'],
        coat: '毛色', coats: ['三花', '黑貓', '橘貓', '灰貓', '暹羅貓', '白貓', '自訂'],
        'fur-color': '毛色', 'patch-color': '花紋', 'eye-color': '眼睛', size: '大小',
        'show-dot': ['中間點', '標出實際會點到的位置'], 'dot-size': '中間點大小', 'dot-color': '中間點顏色',
        'show-shapes': ['跟著換形狀', '移到文字、連結或視窗邊緣時，換成對應的游標'],
        'react-clicks': ['點擊與拖曳', '按一下就揮掌，按住就抓著一起走'],
        'react-scroll': ['捲動', '朝捲動的方向打滾'],
        'react-shake': ['用力甩動', '甩得太大力，貓咪會頭暈跌倒'],
        'react-purr': ['輕輕撫摸', '慢慢來回移動，貓咪會呼嚕'],
        'react-volume': ['調整音量', '冒出 MEOW 對話框，音量越大框越大'],
        'react-busy': ['等待程式', '程式忙碌時，坐著陪你等'],
        'sleep-after': ['睡覺', '停著不動這麼久，就會睡著'],
        'pause-in-fullscreen': ['全螢幕時休息', '看影片、玩遊戲時，換回一般游標'],
        'toggle-shortcut': ['切換貓咪', '用按鍵暫時關掉貓咪，再按一次就回來'],
        noShortcut: '未設定', pressKeys: '請按下按鍵組合', pressHelp: '按 Esc 取消，按 Backspace 清除',
        restore: ['還原預設值', '把所有設定改回原本的樣子'], restoreButton: '還原',
        pixels: n => `${n} 像素`, unit: '秒', never: '不睡覺',
        onlyWayland: '貓與滑鼠需要 Wayland 工作階段。請在登入畫面選擇一般的 Ubuntu 或 GNOME，而不是「Xorg」。',
    },
    en: {
        looks: 'Looks', reactions: 'Reactions', compatibility: 'Compatibility',
        acts: ['Walk', 'Run', 'Swat', 'Drag', 'Roll', 'Wait', 'Stretch', 'Purr', 'Dizzy', 'Meow', 'Sit', 'Sleep'],
        stage: 'Preview of the cat', realSize: 'Real size', drag: 'Drag to turn the cat',
        dot: 'Dot', cat: 'Cat',
        style: 'Style', styles: ['Sticker', 'Inked', 'No glint', 'No nose'],
        coat: 'Coat', coats: ['Calico', 'Black', 'Orange', 'Gray', 'Siamese', 'White', 'Custom'],
        'fur-color': 'Fur', 'patch-color': 'Pattern', 'eye-color': 'Eyes', size: 'Size',
        'show-dot': ['Dot', 'Marks the spot that you really click'], 'dot-size': 'Size of the dot', 'dot-color': 'Colour of the dot',
        'show-shapes': ['Special pointers', 'Take the place of the dot over text, links and window edges'],
        'react-clicks': ['Clicking and dragging', 'Swats at every click and holds on while you drag'],
        'react-scroll': ['Scrolling', 'Rolls over in the same direction'],
        'react-shake': ['Shaking', 'Gets dizzy and falls over if you shake hard'],
        'react-purr': ['Petting', 'Purrs when you move slowly to and fro'],
        'react-volume': ['Volume', 'Shows a MEOW bubble, larger when it is louder'],
        'react-busy': ['Waiting', 'Sits with you while a program is busy'],
        'sleep-after': ['Sleeping', 'Falls asleep after resting for this long'],
        'pause-in-fullscreen': ['Rest in full screen', 'Brings back the ordinary pointer for films and games'],
        'toggle-shortcut': ['Switch the cat', 'Keys that send the cat away for a while and call it back'],
        noShortcut: 'Not set', pressKeys: 'Press the new keys', pressHelp: 'Esc cancels, Backspace removes the keys',
        restore: ['Restore defaults', 'Sets everything back to how it was at first'], restoreButton: 'Restore',
        pixels: n => `${n} px`, unit: 'seconds', never: 'never',
        onlyWayland: 'Cat and Mouse needs a Wayland session. Choose the ordinary Ubuntu or GNOME session at login, not the one named “Xorg”.',
    },
};

export const T = TEXTS[GLib.get_language_names()[0].startsWith('zh') ? 'zh' : 'en'];
