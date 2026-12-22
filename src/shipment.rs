//! Works out which home city card each shipment command sent.
//!
//! A shipment is cmd 2 with proto_id 0xFFFFFFFF. Its card_index is a position in
//! the player's selected deck (cmd 66) sorted by (card age, position in the civ's
//! home city file), not in the order the replay stores the deck. Checked against
//! the "X Shipment has arrived" chat lines, which follow the command by 40 s.

use crate::game_files::GameFiles;
use crate::types::{Deck, GameAction, Player, ReplayData, StartingPlayer};
use std::collections::{HashMap, HashSet};

/// Time from the order to the arrival of a shipment.
const SHIPMENT_MS: u32 = 40_000;
const UNITED_STATES: u32 = 38;
const NO_CARD: u64 = 0xFFFFFFFF;

/// (tech id, card name) in the order card_index refers to. None if any card is
/// unknown for the civ, because every later position would then be uncertain.
pub fn sorted_deck(files: &GameFiles, civ_id: u32, tech_ids: &[u32], card_names: &[String]) -> Option<Vec<(u32, String)>> {
    let mut cards = Vec::with_capacity(card_names.len());
    for (&id, name) in tech_ids.iter().zip(card_names) {
        cards.push((files.card(civ_id, name)?.rank, id, name.clone()));
    }
    cards.sort_by_key(|c| c.0);
    Some(cards.into_iter().map(|(_, id, name)| (id, name)).collect())
}

/// The player's own deck with this id. The game's ready-made decks (game_id 1) have ids of their own.
fn stored_deck(p: &Player, deck_id: u64) -> Option<&Deck> {
    p.decks.iter().filter(|d| d.deck_id as u64 == deck_id).max_by_key(|d| d.game_id != 1)
}

/// Position in `Player::decks` of the deck picked last, or of the one in play when a saved game was resumed.
pub fn deck_used(replay: &ReplayData, p: &Player) -> Option<usize> {
    let picked = replay.actions.iter().rev().filter(|a| a.command_id == 66 && a.player_slot_id == p.slot_id)
        .find(|a| a.details.get("card_id").and_then(|v| v.as_u64()) == Some(NO_CARD))
        .and_then(|a| stored_deck(p, a.details.get("deck_id")?.as_u64()?));
    let deck = picked.or_else(|| {
        let mut in_play = replay.starting_state.players.iter().find(|s| s.slot_id == p.slot_id)?.deck_in_play.clone()?;
        in_play.sort_unstable();
        p.decks.iter().find(|d| {
            let mut cards = d.tech_ids.clone();
            cards.sort_unstable();
            !cards.is_empty() && cards == in_play
        })
    })?;
    p.decks.iter().position(|d| std::ptr::eq(d, deck))
}

/// Add card_tech_id and card_name to shipments. AI players have no stored deck,
/// so theirs keep only card_index.
///
/// Federal-state cards are a second list. Each state chosen on age-up, and some
/// Mexican revolutions, add theirs to the end of it.
///
/// A revolution replaces the deck by a fixed one from the home city file, once it is
/// complete: its research time after the last click on it. DEReturnMX* brings the deck back.
pub fn resolve_shipment_cards(
    files: &GameFiles, players: &[Player], starting: &[StartingPlayer],
    techs: &HashMap<u32, String>, actions: &mut [GameAction],
) {
    let mut selected: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    let mut federal: HashMap<u32, Vec<String>> = HashMap::new();
    let federal_cards = |name: &str| files.technology(name).map(|t| t.adds_cards.clone()).unwrap_or_default();
    let mut states: HashSet<(u32, String)> = HashSet::new();
    for p in starting {
        let civ = players.iter().find(|q| q.slot_id == p.slot_id).map_or(0, |q| q.civ_id);
        let deck = p.deck_in_play.as_ref().and_then(|ids| {
            let names: Option<Vec<String>> = ids.iter().map(|id| techs.get(id).cloned()).collect();
            sorted_deck(files, civ, ids, &names?)
        });
        if let Some(deck) = deck {
            selected.insert(p.slot_id, deck);
        }
        for t in p.techs.iter().filter(|t| t.researched) {
            federal.entry(p.slot_id).or_default().extend(federal_cards(&t.name));
            states.insert((p.slot_id, t.name.clone()));
        }
    }
    // slot -> (time, nation), in order of time
    let mut revolts: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    for a in actions.iter().filter(|a| a.command_id == 1) {
        let name = a.details.get("tech_name").and_then(|v| v.as_str()).unwrap_or_default();
        if let Some((nation, takes)) = files.technology(name).and_then(|t| Some((t.nation.clone()?, t.research_ms))) {
            let list = revolts.entry(a.player_slot_id).or_default();
            list.retain(|r| r.1 != nation);
            list.push((a.time + takes, nation));
        }
    }
    for action in actions.iter_mut() {
        let slot = action.player_slot_id;
        let field = |key: &str| action.details.get(key).and_then(|v| v.as_u64());
        match action.command_id {
            1 => {
                let name = action.details.get("tech_name").and_then(|v| v.as_str()).unwrap_or_default();
                let cards = federal_cards(name);
                // Every extra click on the button is recorded too.
                if !cards.is_empty() && states.insert((slot, name.to_string())) {
                    federal.entry(slot).or_default().extend(cards);
                    // The United States get two more by themselves in the Industrial Age.
                    if files.technology(name).is_some_and(|t| t.ages.contains(&4)) && players.iter().any(|p| p.slot_id == slot && p.civ_id == UNITED_STATES) {
                        federal.entry(slot).or_default().extend(federal_cards("DEAddFactoriesToDeck"));
                    }
                }
            }
            66 if field("card_id") == Some(NO_CARD) => {
                let deck_id = field("deck_id");
                let deck = players.iter().find(|p| p.slot_id == slot).and_then(|p| {
                    let d = stored_deck(p, deck_id?)?;
                    sorted_deck(files, p.civ_id, &d.tech_ids, &d.card_names)
                });
                match deck {
                    Some(deck) => selected.insert(slot, deck),
                    None => selected.remove(&slot),
                };
            }
            2 => {
                let index = field("card_index").map(|i| i as usize);
                let card = if action.details.contains_key("federal_card") {
                    index.and_then(|i| {
                        let name = federal.get(&slot)?.get(i)?;
                        let id = techs.iter().find(|(_, n)| n.as_str() == name.as_str())?.0;
                        Some((*id, name.clone()))
                    })
                } else if let Some((_, nation)) = revolts.get(&slot).and_then(|l| l.iter().rev().find(|r| r.0 <= action.time)).filter(|r| r.1 != "-") {
                    let civ = players.iter().find(|p| p.slot_id == slot).map_or(0, |p| p.civ_id);
                    index.and_then(|i| {
                        let name = files.revolt_deck(civ, nation)?.get(i)?.clone();
                        let id = techs.iter().find(|(_, n)| n.eq_ignore_ascii_case(&name))?.0;
                        Some((*id, name))
                    })
                } else {
                    index.and_then(|i| selected.get(&slot)?.get(i).cloned())
                };
                if let Some((id, name)) = card {
                    if let Some(nation) = files.technology(&name).and_then(|t| t.nation.clone()) {
                        revolts.entry(slot).or_default().push((action.time + SHIPMENT_MS, nation));
                    }
                    action.details.insert("card_tech_id".into(), id.into());
                    action.details.insert("card_name".into(), name.into());
                }
            }
            _ => {}
        }
    }
}
