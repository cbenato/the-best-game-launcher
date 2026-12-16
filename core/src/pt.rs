//! Portuguese words for game info, used when the interface is in Portuguese.

pub(crate) const MONTHS: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];

/// Genre in Portuguese, or empty for the uncommon ones.
pub(crate) fn genre(name: &str) -> &'static str {
    match name {
        "action" => "Ação",
        "adventure" => "Aventura",
        "platform" | "platformer" => "Plataforma",
        "2d platformer" => "Plataforma 2D",
        "3d platformer" => "Plataforma 3D",
        "racing" => "Corrida",
        "sports" => "Esportes",
        "puzzle" => "Quebra-cabeça",
        "fighting" => "Luta",
        "strategy" => "Estratégia",
        "simulation" => "Simulação",
        "shooter" => "Tiro",
        "party" => "Festa",
        "music" => "Música",
        "sport" => "Esportes",
        "simulator" => "Simulação",
        "real time strategy (rts)" => "Estratégia em tempo real",
        "turn-based strategy (tbs)" => "Estratégia por turnos",
        "hack and slash/beat 'em up" => "Pancadaria",
        "quiz/trivia" => "Perguntas",
        "visual novel" => "Visual novel",
        "card & board game" => "Cartas e tabuleiro",
        _ => "",
    }
}
