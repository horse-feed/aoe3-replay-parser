//! Works out which home city card each shipment command sent.
//!
//! A shipment is cmd 2 with proto_id 0xFFFFFFFF. Its card_index is a position in
//! the player's selected deck (cmd 66) sorted by (card age, position in the civ's
//! home city file), not in the order the replay stores the deck. Checked against
//! the "X Shipment has arrived" chat lines, which follow the command by 40 s.

use crate::lookup::{federal_cards, hc_card_rank, revolt_deck, revolution};
use crate::types::{GameAction, Player, StartingPlayer};
use std::collections::{HashMap, HashSet};

const NO_CARD: u64 = 0xFFFFFFFF;

/// (tech id, card name) in the order card_index refers to. None if any card is
/// unknown for the civ, because every later position would then be uncertain.
pub fn sorted_deck(build_number: u32, civ_id: u32, tech_ids: &[u32], card_names: &[String]) -> Option<Vec<(u32, String)>> {
    let mut cards = Vec::with_capacity(card_names.len());
    for (&id, name) in tech_ids.iter().zip(card_names) {
        cards.push((hc_card_rank(build_number, civ_id, name)?, id, name.clone()));
    }
    cards.sort_by_key(|c| c.0);
    Some(cards.into_iter().map(|(_, id, name)| (id, name)).collect())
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
    build_number: u32, players: &[Player], starting: &[StartingPlayer],
    techs: &HashMap<u32, String>, actions: &mut [GameAction],
) {
    let mut selected: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    let mut federal: HashMap<u32, Vec<&'static str>> = HashMap::new();
    let mut states: HashSet<(u32, String)> = HashSet::new();
    for p in starting {
        let civ = players.iter().find(|q| q.slot_id == p.slot_id).map_or(0, |q| q.civ_id);
        let deck = p.deck_in_play.as_ref().and_then(|ids| {
            let names: Option<Vec<String>> = ids.iter().map(|id| techs.get(id).cloned()).collect();
            sorted_deck(build_number, civ, ids, &names?)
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
    let mut revolts: HashMap<u32, Vec<(u32, &'static str)>> = HashMap::new();
    for a in actions.iter().filter(|a| a.command_id == 1) {
        let name = a.details.get("tech_name").and_then(|v| v.as_str()).unwrap_or_default();
        if let Some((nation, takes)) = revolution(build_number, name) {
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
                }
            }
            66 if field("card_id") == Some(NO_CARD) => {
                let deck_id = field("deck_id");
                let deck = players.iter().find(|p| p.slot_id == slot).and_then(|p| {
                    let d = p.decks.iter().find(|d| Some(d.deck_id as u64) == deck_id)?;
                    sorted_deck(build_number, p.civ_id, &d.tech_ids, &d.card_names)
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
                        let name = *federal.get(&slot)?.get(i)?;
                        let id = techs.iter().find(|(_, n)| *n == name)?.0;
                        Some((*id, name.to_string()))
                    })
                } else if let Some((_, nation)) = revolts.get(&slot).and_then(|l| l.iter().rev().find(|r| r.0 <= action.time)).filter(|r| r.1 != "-") {
                    let civ = players.iter().find(|p| p.slot_id == slot).map_or(0, |p| p.civ_id);
                    index.and_then(|i| {
                        let name = *revolt_deck(build_number, civ, nation)?.get(i)?;
                        let id = techs.iter().find(|(_, n)| n.eq_ignore_ascii_case(name))?.0;
                        Some((*id, name.to_string()))
                    })
                } else {
                    index.and_then(|i| selected.get(&slot)?.get(i).cloned())
                };
                if let Some((id, name)) = card {
                    action.details.insert("card_tech_id".into(), id.into());
                    action.details.insert("card_name".into(), name.into());
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_order_is_age_then_home_city_position() {
        // French: Hand Cavalry Hitpoints (age 1) sorts after an age 0 card.
        let ids = [754, 711];
        let names = ["HCHandCavalryHitpointsFrench".to_string(), "HCShipWoodCrates1".to_string()];
        let deck = sorted_deck(386756, 3, &ids, &names).unwrap();
        assert_eq!(deck[1].1, "HCHandCavalryHitpointsFrench");
    }

    #[test]
    fn unknown_card_makes_the_deck_unresolvable() {
        assert!(sorted_deck(386756, 3, &[1], &["NotACard".to_string()]).is_none());
    }
}
