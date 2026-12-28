use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy)]
pub struct KeyDef {
    pub usage: u8,
    pub name: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub description: &'static str,
}

pub const CATEGORY_ORDER: &[&str] = &[
    "Funciones",
    "Letras y números",
    "Símbolos",
    "Navegación",
    "Teclado numérico",
];

pub const KEYS: &[KeyDef] = &[
    // Funciones
    KeyDef { usage: 0x29, name: "Esc", label: "Esc", category: "Funciones", description: "Escape" },
    KeyDef { usage: 0x3A, name: "F1", label: "F1", category: "Funciones", description: "Función 1" },
    KeyDef { usage: 0x3B, name: "F2", label: "F2", category: "Funciones", description: "Función 2" },
    KeyDef { usage: 0x3C, name: "F3", label: "F3", category: "Funciones", description: "Función 3" },
    KeyDef { usage: 0x3D, name: "F4", label: "F4", category: "Funciones", description: "Función 4" },
    KeyDef { usage: 0x3E, name: "F5", label: "F5", category: "Funciones", description: "Función 5" },
    KeyDef { usage: 0x3F, name: "F6", label: "F6", category: "Funciones", description: "Función 6" },
    KeyDef { usage: 0x40, name: "F7", label: "F7", category: "Funciones", description: "Función 7" },
    KeyDef { usage: 0x41, name: "F8", label: "F8", category: "Funciones", description: "Función 8" },
    KeyDef { usage: 0x42, name: "F9", label: "F9", category: "Funciones", description: "Función 9" },
    KeyDef { usage: 0x43, name: "F10", label: "F10", category: "Funciones", description: "Función 10" },
    KeyDef { usage: 0x44, name: "F11", label: "F11", category: "Funciones", description: "Función 11" },
    KeyDef { usage: 0x45, name: "F12", label: "F12", category: "Funciones", description: "Función 12" },
    KeyDef { usage: 0x68, name: "F13", label: "F13", category: "Funciones", description: "Función 13" },
    KeyDef { usage: 0x69, name: "F14", label: "F14", category: "Funciones", description: "Función 14" },
    KeyDef { usage: 0x6A, name: "F15", label: "F15", category: "Funciones", description: "Función 15" },
    KeyDef { usage: 0x6B, name: "F16", label: "F16", category: "Funciones", description: "Función 16" },
    KeyDef { usage: 0x6C, name: "F17", label: "F17", category: "Funciones", description: "Función 17" },
    KeyDef { usage: 0x6D, name: "F18", label: "F18", category: "Funciones", description: "Función 18" },
    KeyDef { usage: 0x6E, name: "F19", label: "F19", category: "Funciones", description: "Función 19" },
    KeyDef { usage: 0x6F, name: "F20", label: "F20", category: "Funciones", description: "Función 20" },
    KeyDef { usage: 0x70, name: "F21", label: "F21", category: "Funciones", description: "Función 21" },
    KeyDef { usage: 0x71, name: "F22", label: "F22", category: "Funciones", description: "Función 22" },
    KeyDef { usage: 0x72, name: "F23", label: "F23", category: "Funciones", description: "Función 23" },
    KeyDef { usage: 0x73, name: "F24", label: "F24", category: "Funciones", description: "Función 24" },
    // Letras
    KeyDef { usage: 0x04, name: "A", label: "A", category: "Letras y números", description: "Letra A" },
    KeyDef { usage: 0x05, name: "B", label: "B", category: "Letras y números", description: "Letra B" },
    KeyDef { usage: 0x06, name: "C", label: "C", category: "Letras y números", description: "Letra C" },
    KeyDef { usage: 0x07, name: "D", label: "D", category: "Letras y números", description: "Letra D" },
    KeyDef { usage: 0x08, name: "E", label: "E", category: "Letras y números", description: "Letra E" },
    KeyDef { usage: 0x09, name: "F", label: "F", category: "Letras y números", description: "Letra F" },
    KeyDef { usage: 0x0A, name: "G", label: "G", category: "Letras y números", description: "Letra G" },
    KeyDef { usage: 0x0B, name: "H", label: "H", category: "Letras y números", description: "Letra H" },
    KeyDef { usage: 0x0C, name: "I", label: "I", category: "Letras y números", description: "Letra I" },
    KeyDef { usage: 0x0D, name: "J", label: "J", category: "Letras y números", description: "Letra J" },
    KeyDef { usage: 0x0E, name: "K", label: "K", category: "Letras y números", description: "Letra K" },
    KeyDef { usage: 0x0F, name: "L", label: "L", category: "Letras y números", description: "Letra L" },
    KeyDef { usage: 0x10, name: "M", label: "M", category: "Letras y números", description: "Letra M" },
    KeyDef { usage: 0x11, name: "N", label: "N", category: "Letras y números", description: "Letra N" },
    KeyDef { usage: 0x12, name: "O", label: "O", category: "Letras y números", description: "Letra O" },
    KeyDef { usage: 0x13, name: "P", label: "P", category: "Letras y números", description: "Letra P" },
    KeyDef { usage: 0x14, name: "Q", label: "Q", category: "Letras y números", description: "Letra Q" },
    KeyDef { usage: 0x15, name: "R", label: "R", category: "Letras y números", description: "Letra R" },
    KeyDef { usage: 0x16, name: "S", label: "S", category: "Letras y números", description: "Letra S" },
    KeyDef { usage: 0x17, name: "T", label: "T", category: "Letras y números", description: "Letra T" },
    KeyDef { usage: 0x18, name: "U", label: "U", category: "Letras y números", description: "Letra U" },
    KeyDef { usage: 0x19, name: "V", label: "V", category: "Letras y números", description: "Letra V" },
    KeyDef { usage: 0x1A, name: "W", label: "W", category: "Letras y números", description: "Letra W" },
    KeyDef { usage: 0x1B, name: "X", label: "X", category: "Letras y números", description: "Letra X" },
    KeyDef { usage: 0x1C, name: "Y", label: "Y", category: "Letras y números", description: "Letra Y" },
    KeyDef { usage: 0x1D, name: "Z", label: "Z", category: "Letras y números", description: "Letra Z" },
    // Números
    KeyDef { usage: 0x1E, name: "1", label: "1", category: "Letras y números", description: "Número 1" },
    KeyDef { usage: 0x1F, name: "2", label: "2", category: "Letras y números", description: "Número 2" },
    KeyDef { usage: 0x20, name: "3", label: "3", category: "Letras y números", description: "Número 3" },
    KeyDef { usage: 0x21, name: "4", label: "4", category: "Letras y números", description: "Número 4" },
    KeyDef { usage: 0x22, name: "5", label: "5", category: "Letras y números", description: "Número 5" },
    KeyDef { usage: 0x23, name: "6", label: "6", category: "Letras y números", description: "Número 6" },
    KeyDef { usage: 0x24, name: "7", label: "7", category: "Letras y números", description: "Número 7" },
    KeyDef { usage: 0x25, name: "8", label: "8", category: "Letras y números", description: "Número 8" },
    KeyDef { usage: 0x26, name: "9", label: "9", category: "Letras y números", description: "Número 9" },
    KeyDef { usage: 0x27, name: "0", label: "0", category: "Letras y números", description: "Número 0" },
    // Edición
    KeyDef { usage: 0x28, name: "Enter", label: "Enter", category: "Letras y números", description: "Enter (principal)" },
    KeyDef { usage: 0x2A, name: "Backspace", label: "Retroceso", category: "Letras y números", description: "Retroceso" },
    KeyDef { usage: 0x2B, name: "Tab", label: "Tab", category: "Letras y números", description: "Tabulador" },
    KeyDef { usage: 0x2C, name: "Space", label: "Espacio", category: "Letras y números", description: "Barra espaciadora" },
    KeyDef { usage: 0x39, name: "CapsLock", label: "Bloq Mayús", category: "Letras y números", description: "Bloqueo de mayúsculas" },
    // Símbolos
    KeyDef { usage: 0x35, name: "Grave", label: "` ~", category: "Símbolos", description: "Acento grave / tilde" },
    KeyDef { usage: 0x2D, name: "Minus", label: "- _", category: "Símbolos", description: "Menos / guion bajo" },
    KeyDef { usage: 0x2E, name: "Equal", label: "= +", category: "Símbolos", description: "Igual / más" },
    KeyDef { usage: 0x2F, name: "LeftBracket", label: "[ {", category: "Símbolos", description: "Corchete izquierdo" },
    KeyDef { usage: 0x30, name: "RightBracket", label: "] }", category: "Símbolos", description: "Corchete derecho" },
    KeyDef { usage: 0x31, name: "Backslash", label: "\\ |", category: "Símbolos", description: "Barra invertida" },
    KeyDef { usage: 0x33, name: "Semicolon", label: "; :", category: "Símbolos", description: "Punto y coma" },
    KeyDef { usage: 0x34, name: "Quote", label: "' \"", category: "Símbolos", description: "Comilla" },
    KeyDef { usage: 0x36, name: "Comma", label: ", <", category: "Símbolos", description: "Coma" },
    KeyDef { usage: 0x37, name: "Period", label: ". >", category: "Símbolos", description: "Punto" },
    KeyDef { usage: 0x38, name: "Slash", label: "/ ?", category: "Símbolos", description: "Barra inclinada" },
    KeyDef { usage: 0x64, name: "NonUsBackslash", label: "\\ | (ISO)", category: "Símbolos", description: "Barra invertida ISO" },
    // Navegación
    KeyDef { usage: 0x46, name: "PrintScreen", label: "Impr Pant", category: "Navegación", description: "Imprimir pantalla" },
    KeyDef { usage: 0x47, name: "ScrollLock", label: "Bloq Despl", category: "Navegación", description: "Bloqueo de desplazamiento" },
    KeyDef { usage: 0x48, name: "Pause", label: "Pausa", category: "Navegación", description: "Pausa / Inter" },
    KeyDef { usage: 0x49, name: "Insert", label: "Insert", category: "Navegación", description: "Insertar" },
    KeyDef { usage: 0x4A, name: "Home", label: "Inicio", category: "Navegación", description: "Inicio" },
    KeyDef { usage: 0x4B, name: "PageUp", label: "Re Pág", category: "Navegación", description: "Página arriba" },
    KeyDef { usage: 0x4C, name: "Delete", label: "Supr", category: "Navegación", description: "Suprimir" },
    KeyDef { usage: 0x4D, name: "End", label: "Fin", category: "Navegación", description: "Fin" },
    KeyDef { usage: 0x4E, name: "PageDown", label: "Av Pág", category: "Navegación", description: "Página abajo" },
    KeyDef { usage: 0x4F, name: "Right", label: "→", category: "Navegación", description: "Flecha derecha" },
    KeyDef { usage: 0x50, name: "Left", label: "←", category: "Navegación", description: "Flecha izquierda" },
    KeyDef { usage: 0x51, name: "Down", label: "↓", category: "Navegación", description: "Flecha abajo" },
    KeyDef { usage: 0x52, name: "Up", label: "↑", category: "Navegación", description: "Flecha arriba" },
    KeyDef { usage: 0x65, name: "Menu", label: "Menú", category: "Navegación", description: "Menú contextual" },
    // Teclado numérico
    KeyDef { usage: 0x53, name: "NumLock", label: "Bloq Num", category: "Teclado numérico", description: "Bloqueo numérico" },
    KeyDef { usage: 0x54, name: "PadSlash", label: "Num /", category: "Teclado numérico", description: "División numérica" },
    KeyDef { usage: 0x55, name: "PadAsterisk", label: "Num *", category: "Teclado numérico", description: "Multiplicación numérica" },
    KeyDef { usage: 0x56, name: "PadMinus", label: "Num -", category: "Teclado numérico", description: "Resta numérica" },
    KeyDef { usage: 0x57, name: "PadPlus", label: "Num +", category: "Teclado numérico", description: "Suma numérica" },
    KeyDef { usage: 0x58, name: "PadEnter", label: "Num Enter", category: "Teclado numérico", description: "Enter numérico" },
    KeyDef { usage: 0x59, name: "Pad1", label: "Num 1", category: "Teclado numérico", description: "Tecla numérica 1" },
    KeyDef { usage: 0x5A, name: "Pad2", label: "Num 2", category: "Teclado numérico", description: "Tecla numérica 2" },
    KeyDef { usage: 0x5B, name: "Pad3", label: "Num 3", category: "Teclado numérico", description: "Tecla numérica 3" },
    KeyDef { usage: 0x5C, name: "Pad4", label: "Num 4", category: "Teclado numérico", description: "Tecla numérica 4" },
    KeyDef { usage: 0x5D, name: "Pad5", label: "Num 5", category: "Teclado numérico", description: "Tecla numérica 5" },
    KeyDef { usage: 0x5E, name: "Pad6", label: "Num 6", category: "Teclado numérico", description: "Tecla numérica 6" },
    KeyDef { usage: 0x5F, name: "Pad7", label: "Num 7", category: "Teclado numérico", description: "Tecla numérica 7" },
    KeyDef { usage: 0x60, name: "Pad8", label: "Num 8", category: "Teclado numérico", description: "Tecla numérica 8" },
    KeyDef { usage: 0x61, name: "Pad9", label: "Num 9", category: "Teclado numérico", description: "Tecla numérica 9" },
    KeyDef { usage: 0x62, name: "Pad0", label: "Num 0", category: "Teclado numérico", description: "Tecla numérica 0" },
    KeyDef { usage: 0x63, name: "PadPeriod", label: "Num .", category: "Teclado numérico", description: "Punto numérico" },
    KeyDef { usage: 0x67, name: "PadEqual", label: "Num =", category: "Teclado numérico", description: "Igual numérico" },
    // Multimedia / sistema
    KeyDef { usage: 0x7F, name: "Mute", label: "Silenciar", category: "Navegación", description: "Silenciar audio" },
    KeyDef { usage: 0x80, name: "VolumeUp", label: "Vol +", category: "Navegación", description: "Subir volumen" },
    KeyDef { usage: 0x81, name: "VolumeDown", label: "Vol -", category: "Navegación", description: "Bajar volumen" },
    KeyDef { usage: 0x66, name: "Power", label: "Encendido", category: "Navegación", description: "Botón de encendido" },
    KeyDef { usage: 0x74, name: "Execute", label: "Ejecutar", category: "Navegación", description: "Abrir" },
    KeyDef { usage: 0x75, name: "Help", label: "Ayuda", category: "Navegación", description: "Ayuda" },
    KeyDef { usage: 0x7C, name: "Copy", label: "Copiar", category: "Navegación", description: "Copiar" },
    KeyDef { usage: 0x7D, name: "Paste", label: "Pegar", category: "Navegación", description: "Pegar" },
    KeyDef { usage: 0x7E, name: "Find", label: "Buscar", category: "Navegación", description: "Buscar" },
];

pub const F1_TO_F12: &[&str] = &[
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
];

pub fn usage_to_name(usage: u8) -> Option<&'static str> {
    KEYS.iter().find(|k| k.usage == usage).map(|k| k.name)
}

pub fn key_info(name: &str) -> Option<&'static KeyDef> {
    KEYS.iter().find(|k| k.name == name)
}

pub fn key_label(name: &str) -> &str {
    key_info(name).map(|k| k.label).unwrap_or(name)
}

pub fn is_known_key(name: &str) -> bool {
    key_info(name).is_some()
}

pub fn parse_boot_report(report: &[u8]) -> BTreeSet<u8> {
    let mut pressed = BTreeSet::new();
    if report.len() < 8 {
        return pressed;
    }
    for &value in &report[2..8] {
        if matches!(value, 0 | 1 | 2 | 3) || (0xE0..=0xE7).contains(&value) {
            continue;
        }
        pressed.insert(value);
    }
    pressed
}

pub fn diff_report(prev: &BTreeSet<u8>, curr: &BTreeSet<u8>) -> (Vec<u8>, Vec<u8>) {
    let down = curr.difference(prev).copied().collect();
    let up = prev.difference(curr).copied().collect();
    (down, up)
}
