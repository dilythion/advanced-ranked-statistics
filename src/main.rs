use std::fs::File;
use std::io::{self, prelude::*, BufReader};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
struct ResultInput {
    time: u32,
    uuid: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
struct PlayerInput {
    uuid: String,
    nickname: String,
}

#[derive(Serialize, Deserialize, Debug)]
struct CompletionInput {
    time: u32,
    uuid: String,
}

#[allow(non_snake_case)]
#[derive(Serialize, Deserialize, Debug)]
struct GameInput {
    id: u32,
    date: u64,
    r#type: u8,
    result: Option<ResultInput>,
    players: Vec<PlayerInput>,
    seedType: Option<String>,
    bastionType: Option<String>,
    decayed: bool,
    completions: Vec<CompletionInput>,
}

#[derive(Debug)]
enum GameResult {
    Won {
        winner: String,
        loser: String,
    },
    Draw {
        players: [String; 2],
    },
}

impl GameResult {
    fn players(&self) -> [String; 2] {
        match &self {
            GameResult::Draw { players } => players.clone(),
            GameResult::Won { winner, loser } => [winner.clone(), loser.clone()],
        }
    }
}

#[derive(Debug)]
enum SeedType {
    Village,
    DesertTemple,
    RuinedPortal,
    Shipwreck,
    BuriedTreasure,
}

#[derive(Debug, Copy, Clone)]
enum BastionType {
    Stables,
    Housing,
    Bridge,
    Treasure,
}

#[allow(dead_code)]
#[derive(Debug)]
struct Game {
    id: u32,
    result: GameResult,
    seed_type: SeedType,
    bastion_type: Option<BastionType>,
    forfeit: bool,
    time: u32,
    timestamp: u64,
}

impl Game {
    fn players(&self) -> [String; 2] {
        match &self.result {
            GameResult::Draw { players } => players.clone(),
            GameResult::Won { winner, loser } => [winner.clone(), loser.clone()],
        }
    }
}

#[derive(Debug, Clone)]
struct Player {
    elo: f64,
    games: u32,
}

fn elo_estimation_loops(n: u32, cache_file_path: &str, seasons: Vec<&str>) {
    let contents = std::fs::read_to_string(cache_file_path).unwrap();
    let lines: Vec<&str> = contents.split("\n").collect();

    let previous_iterations: u32 = match lines[0].parse() {
        Ok(num) => num,
        Err(_) => 0,
    };

    let mut elo = std::collections::HashMap::new();
    let mut elo_estimate = std::collections::HashMap::new();
    let mut previous_elo_estimates: std::collections::HashMap<String, f64> = std::collections::HashMap::new();

    for line in lines {
        let parts: Vec<&str> = line.split(" ").collect();
        if parts.len() >= 2 {
            let elo_estimate_value: f64 = match parts[1].parse() {
                Ok(num) => num,
                Err(_) => continue,
            };
            elo.insert(parts[0].to_string(), Player {
                elo: elo_estimate_value,
                games: 0,
            });
        }
    }

    let mut game_results = vec![];
    for (season, path) in seasons.iter().enumerate() {
        println!("reading season {} results", season + 1);

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            game_results.push(
                match value.result.clone().unwrap().uuid {
                    None => GameResult::Draw {
                        players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                    },
                    Some(uuid) => GameResult::Won {
                        winner: uuid.clone(),
                        loser: if value.players[0].uuid == uuid {
                            value.players[1].uuid.clone()
                        } else {
                            value.players[0].uuid.clone()
                        }
                    }
                }
            );
        }
    }

    for big_loop in 0..n {
        for game_result in game_results.iter() {
            for player in game_result.players() {
                if let None = elo.get(&player) {
                    elo.insert(player, Player {
                        elo: 1000.0,
                        games: 0,
                    });
                }
            }
                
            let k = 10.0;

            match game_result {
                GameResult::Draw { players } => {
                    let ratings = [elo.get(&players[0]).unwrap().clone(), elo.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    if ratings[0].games == 0 {
                        elo_estimate.insert(players[0].clone(), [ratings[0].elo + change, 1.0]);
                    } else if ratings[0].games + 1 <= 128 {
                        let v = elo_estimate.get_mut(&players[0]).unwrap();
                        let w = (128.0 - ratings[0].games as f64) / 128.0;
                        v[0] += (ratings[0].elo + change) * w;
                        v[1] += w;
                    }
                    elo.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    if ratings[1].games == 0 {
                        elo_estimate.insert(players[1].clone(), [ratings[1].elo - change, 1.0]);
                    } else if ratings[1].games + 1 <= 128 {
                        let v = elo_estimate.get_mut(&players[1]).unwrap();
                        let w = (128.0 - ratings[1].games as f64) / 128.0;
                        v[0] += (ratings[1].elo - change) * w;
                        v[1] += w;
                    }
                    elo.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });
                }
                GameResult::Won { winner, loser } => {
                    let rating_winner = elo.get(winner).unwrap().clone();
                    let rating_loser = elo.get(loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    if rating_winner.games == 0 {
                        elo_estimate.insert(winner.clone(), [rating_winner.elo + winner_change, 1.0]);
                    } else if rating_winner.games + 1 <= 128 {
                        let v = elo_estimate.get_mut(&winner.clone()).unwrap();
                        let w = (128.0 - rating_winner.games as f64) / 128.0;
                        v[0] += (rating_winner.elo + winner_change) * w;
                        v[1] += w;
                    }
                    elo.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    if rating_loser.games == 0 {
                        elo_estimate.insert(loser.clone(), [rating_loser.elo - winner_change, 1.0]);
                    } else if rating_loser.games + 1 <= 128 {
                        let v = elo_estimate.get_mut(&loser.clone()).unwrap();
                        let w = (128.0 - rating_loser.games as f64) / 128.0;
                        v[0] += (rating_loser.elo - winner_change) * w;
                        v[1] += w;
                    }
                    elo.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });
                }
            }
        }

        let mut file_output = String::new();
        file_output += &format!("{}\n", previous_iterations + big_loop + 1);
        for season in &seasons {
            file_output += &format!("{season}\n");
        }

        let mut estimate_sum = 0.0;
        let mut estimate_count = 0;
        for k in elo_estimate.keys() {
            let v = elo_estimate.get(k).unwrap();

            let mut new_elo = (*v)[0] / (*v)[1];

            // because of uncertainty you twice draw (like win and lose without order) to an average player
            let probability = 1.0 / (1.0 + 10.0_f64.powf((1000.0 - new_elo) / 400.0));
            let change = 10.0 * (0.5 - probability);
            new_elo += change;
            let probability = 1.0 / (1.0 + 10.0_f64.powf((1000.0 - new_elo) / 400.0));
            let change = 10.0 * (0.5 - probability);
            new_elo += change;

            estimate_sum += new_elo;
            estimate_count += 1;
        }
        let estimate_adjustment = 1000.0 - estimate_sum / estimate_count as f64;
        let mut elo_delta = 0.0;

        for k in elo_estimate.keys() {
            let v = elo_estimate.get(k).unwrap();

            let p = elo.get_mut(k).unwrap();
            let mut new_elo = (*v)[0] / (*v)[1] + estimate_adjustment;
            
            let probability = 1.0 / (1.0 + 10.0_f64.powf((1000.0 - new_elo) / 400.0));
            let change = 10.0 * (0.5 - probability);
            new_elo += change;
            let probability = 1.0 / (1.0 + 10.0_f64.powf((1000.0 - new_elo) / 400.0));
            let change = 10.0 * (0.5 - probability);
            new_elo += change;

            let previous_elo_result = previous_elo_estimates.get(k);
            let previous_elo_estimate = match previous_elo_result {
                None => 1000.0,
                Some(value) => *value,
            };

            elo_delta += (previous_elo_estimate - new_elo).abs();
            p.elo = new_elo;
            previous_elo_estimates.insert(k.clone(), new_elo);
            file_output += &format!("{k} {} {}\n", p.elo, p.games);
            p.games = 0;
        }
        elo_estimate.clear();
        std::fs::write(cache_file_path, file_output).unwrap();
        println!("new cache written, delta={elo_delta:.2}");
    }
}

fn generate_graphs(uuids: Vec<String>, seasons: Vec<&str>) {
    let mut elo = std::collections::HashMap::new();
    let contents = std::fs::read_to_string("./data/cache").unwrap();
    let lines: Vec<&str> = contents.split("\n").collect();

    for line in lines {
        let parts: Vec<&str> = line.split(" ").collect();
        if parts.len() >= 2 {
            let elo_estimate_value: f64 = parts[1].parse().unwrap();
            elo.insert(parts[0].to_string(), Player {
                elo: elo_estimate_value,
                games: 0,
            });
        }
    }

    let mut contents = vec![];
    for uuid in &uuids {
        contents.push(match elo.get(uuid) {
            Some(initial) => format!("{:.2}\n", initial.elo),
            None => format!("1000.00\n"),
        });
    }

    for (season, path) in seasons.iter().enumerate() {
        println!("generating for season {}", season + 1);

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            let game = Game {
                id: value.id,
                result: {
                    match value.result.clone().unwrap().uuid {
                        None => GameResult::Draw {
                            players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                        },
                        Some(uuid) => GameResult::Won {
                            winner: uuid.clone(),
                            loser: if value.players[0].uuid == uuid {
                                value.players[1].uuid.clone()
                            } else {
                                value.players[0].uuid.clone()
                            }
                        }
                    }
                },
                seed_type: match value.seedType.unwrap().as_str() {
                    "VILLAGE" => SeedType::Village,
                    "DESERT_TEMPLE" => SeedType::DesertTemple,
                    "RUINED_PORTAL" => SeedType::RuinedPortal,
                    "SHIPWRECK" => SeedType::Shipwreck,
                    "BURIED_TREASURE" => SeedType::BuriedTreasure,
                    _ => unreachable!(),
                },
                bastion_type: match value.bastionType {
                    Some(data) => match data.as_str() {
                        "TREASURE" => Some(BastionType::Treasure),
                        "HOUSING" => Some(BastionType::Housing),
                        "STABLES" => Some(BastionType::Stables),
                        "BRIDGE" => Some(BastionType::Bridge),
                        _ => unreachable!(),
                    },
                    None => None,
                },
                forfeit: value.completions.len() == 0,
                time: value.result.unwrap().time,
                timestamp: value.date,
            };

            // in case there are no estimates
            for player in game.players() {
                if let None = elo.get(&player) {
                    elo.insert(player, Player {
                        elo: 1000.0,
                        games: 0,
                    });
                }
            }

            let k = 10.0;

            match game.result {
                GameResult::Draw { players } => {
                    let ratings = [elo.get(&players[0]).unwrap().clone(), elo.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    elo.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    elo.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });

                    for player in &players {
                        for (i, uuid) in uuids.iter().enumerate() {
                            if *player == *uuid {
                                contents[i] += &format!("{:.2} {}\n", elo.get(player).unwrap().elo, game.timestamp);
                            }
                        }
                    }
                }
                GameResult::Won { winner, loser } => {
                    let rating_winner = elo.get(&winner).unwrap().clone();
                    let rating_loser = elo.get(&loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    elo.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    elo.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });

                    for player in &[winner, loser] {
                        for (i, uuid) in uuids.iter().enumerate() {
                            if *player == *uuid {
                                contents[i] += &format!("{:.2} {}\n", elo.get(player).unwrap().elo, game.timestamp);
                            }
                        }
                    }
                }
            }
        }
    }

    for i in 0..uuids.len() {
        std::fs::write(format!("./data/graph-{}", uuids[i]), contents[i].clone()).unwrap();
    }
}

fn k_factor_error(k: f64, seasons: &Vec<&str>) -> f64 {
    let mut cost = 0.0;
    let mut games = 0;

    let mut elo = std::collections::HashMap::new();
    let contents = std::fs::read_to_string("./data/cache").unwrap();
    let lines: Vec<&str> = contents.split("\n").collect();

    for line in lines {
        let parts: Vec<&str> = line.split(" ").collect();
        if parts.len() >= 2 {
            let elo_estimate_value: f64 = parts[1].parse().unwrap();
            elo.insert(parts[0].to_string(), Player {
                elo: elo_estimate_value,
                games: 0,
            });
        }
    }

    for (season, path) in seasons.iter().enumerate() {
        println!("calculating for season {}", season + 1);

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            let game = Game {
                id: value.id,
                result: {
                    match value.result.clone().unwrap().uuid {
                        None => GameResult::Draw {
                            players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                        },
                        Some(uuid) => GameResult::Won {
                            winner: uuid.clone(),
                            loser: if value.players[0].uuid == uuid {
                                value.players[1].uuid.clone()
                            } else {
                                value.players[0].uuid.clone()
                            }
                        }
                    }
                },
                seed_type: match value.seedType.unwrap().as_str() {
                    "VILLAGE" => SeedType::Village,
                    "DESERT_TEMPLE" => SeedType::DesertTemple,
                    "RUINED_PORTAL" => SeedType::RuinedPortal,
                    "SHIPWRECK" => SeedType::Shipwreck,
                    "BURIED_TREASURE" => SeedType::BuriedTreasure,
                    _ => unreachable!(),
                },
                bastion_type: match value.bastionType {
                    Some(data) => match data.as_str() {
                        "TREASURE" => Some(BastionType::Treasure),
                        "HOUSING" => Some(BastionType::Housing),
                        "STABLES" => Some(BastionType::Stables),
                        "BRIDGE" => Some(BastionType::Bridge),
                        _ => unreachable!(),
                    },
                    None => None,
                },
                forfeit: value.completions.len() == 0,
                time: value.result.unwrap().time,
                timestamp: value.date,
            };

            // in case there are no estimates
            for player in game.players() {
                if let None = elo.get(&player) {
                    elo.insert(player, Player {
                        elo: 1000.0,
                        games: 0,
                    });
                }
            }

            match game.result {
                GameResult::Draw { players } => {
                    let ratings = [elo.get(&players[0]).unwrap().clone(), elo.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    elo.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    elo.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });

                    cost += (0.5 - probability).abs();
                    games += 1;
                }
                GameResult::Won { winner, loser } => {
                    let rating_winner = elo.get(&winner).unwrap().clone();
                    let rating_loser = elo.get(&loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    elo.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    elo.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });

                    cost += (1.0 - probability_winner).abs();
                    games += 1;
                }
            }
        }
    }

    println!("games={games}");
    cost
}

struct RatingPoint {
    elo: f64,
    time: u64,
}

fn average_new_player_strength_over_time() {
}

// this could be done a lot better as in including initial estimate and then everything after also
fn who_is_better(players: [&str; 2]) {
    let mut output = String::new();

    let mut points = [vec![], vec![]];

    for i in 0..2 {
        let contents = std::fs::read_to_string(format!("./data/graph-{}", players[i])).unwrap();
        let lines: Vec<&str> = contents.split("\n").collect();

        for line in lines {
            let parts: Vec<&str> = line.split(" ").collect();
            if parts.len() != 2 { continue; }

            let elo: f64 = parts[0].parse().unwrap();
            let time: u64 = parts[1].parse().unwrap();

            points[i].push(RatingPoint {
                elo,
                time,
            });
        }
    }

    let mut pi = [0, 0];
    let mut last_rating = [None, None];
    let mut last_time = 0;

    loop {
        if pi[0] == points[0].len() || pi[1] == points[1].len() { break; }

        if points[0][pi[0]].time > points[1][pi[1]].time {
            last_rating[1] = Some(points[1][pi[1]].elo);
            last_time = points[1][pi[1]].time;
            pi[1] += 1;
        } else if points[0][pi[0]].time < points[1][pi[1]].time {
            last_rating[0] = Some(points[0][pi[0]].elo);
            last_time = points[0][pi[0]].time;
            pi[0] += 1;
        } else {
            last_rating[0] = Some(points[0][pi[0]].elo);
            last_rating[1] = Some(points[1][pi[1]].elo);
            last_time = points[1][pi[1]].time;
            pi[0] += 1;
            pi[1] += 1;
        }

        if let Some(r1) = last_rating[0] {
            if let Some(r2) = last_rating[1] {
                output += &format!("{:.2} {}\n", r1 - r2, last_time);
            }
        }
    }
    
    std::fs::write(format!("./data/compare-{}-minus-{}", players[0], players[1]), output.clone()).unwrap();
}

fn dc(p: Vec<f64>) -> Vec<f64> {
    let mut pmf = vec![1.0];
    for i in 1..=p.len() {
        let pi = p[i - 1];
        let mut next_pmf = vec![0.0; i + 1];
        next_pmf[0] = (1.0 - pi) * pmf[0];
        next_pmf[i] = pi * pmf[i - 1];
        for k in 1..=(i - 1) {
            next_pmf[k] = pi * pmf[k - 1] + (1.0 - pi) * pmf[k];
        }
        pmf = next_pmf;
    }
    pmf
}

struct PlayerSeason {
    wins: u32,
    opponents: Vec<f64>,
}

impl PlayerSeason {
    fn multiply(&self, multiplier: u32) -> Self {
        let mut opponents = vec![];
        for _ in 0..multiplier {
            for opponent in &self.opponents {
                opponents.push(*opponent);
            }
        }
        Self {
            opponents,
            wins: self.wins * multiplier,
        }
    }

    // in theory this could fail if step not large enough
    fn performance(&self, rating: f64, step: f64) -> f64 {
        if self.wins == 0 { return -6900.0; }
        //println!("rating={rating:.4} step={step:.4}");
        let mut probabilities = vec![];
        for opponent in &self.opponents {
            probabilities.push(1.0 / (1.0 + 10.0_f64.powf((opponent - rating) / 400.0))); 
        }
        let distribution = dc(probabilities);
        let mut sum = 0.0;
        for w in (self.wins as usize)..=self.opponents.len() {
            sum += distribution[w as usize];
        }
        let target = 0.0000001;
        if (sum - target).abs() < target * 0.01 {
            rating
        } else {
            //println!("sum={sum:.4}");
            if sum > target {
                self.performance(rating - step, step / 2.0)
            } else {
                self.performance(rating + step, step / 2.0)
            }
        }
    }

    // notice how this works for any number of wins
    fn proper_performance(&self, distribution: &std::collections::HashMap::<i32, f64>) -> f64 {
        let mut sum = 0.0;

        for strength in distribution.keys() {
            let amount = distribution.get(strength).unwrap();

            let mut probabilities = vec![];
            for opponent in &self.opponents {
                probabilities.push(1.0 / (1.0 + 10.0_f64.powf((opponent - *strength as f64) / 400.0))); 
            }
            let distribution = dc(probabilities);
            let mut current_sum = 0.0;
            for w in (self.wins as usize)..=self.opponents.len() {
                current_sum += distribution[w as usize];
            }

            sum += current_sum * *amount;
        }

        sum
    }
}

fn evaluate_season(uuids: Vec<String>, seasons: Vec<&str>) {
    let mut elo = std::collections::HashMap::new();
    let mut elo2 = std::collections::HashMap::new();
    let contents = std::fs::read_to_string("./data/cache").unwrap();
    let lines: Vec<&str> = contents.split("\n").collect();

    for line in lines {
        let parts: Vec<&str> = line.split(" ").collect();
        if parts.len() >= 2 {
            let elo_estimate_value: f64 = parts[1].parse().unwrap();
            elo.insert(parts[0].to_string(), Player {
                elo: elo_estimate_value,
                games: 0,
            });
        }
    }

    let k = 10.0;

    for (season, path) in seasons.iter().enumerate() {
        println!("generating for season {}", season + 1);

        if season + 1 == 1 {
            elo2 = elo.clone();
        }

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            let game = Game {
                id: value.id,
                result: {
                    match value.result.clone().unwrap().uuid {
                        None => GameResult::Draw {
                            players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                        },
                        Some(uuid) => GameResult::Won {
                            winner: uuid.clone(),
                            loser: if value.players[0].uuid == uuid {
                                value.players[1].uuid.clone()
                            } else {
                                value.players[0].uuid.clone()
                            }
                        }
                    }
                },
                seed_type: match value.seedType.unwrap().as_str() {
                    "VILLAGE" => SeedType::Village,
                    "DESERT_TEMPLE" => SeedType::DesertTemple,
                    "RUINED_PORTAL" => SeedType::RuinedPortal,
                    "SHIPWRECK" => SeedType::Shipwreck,
                    "BURIED_TREASURE" => SeedType::BuriedTreasure,
                    _ => unreachable!(),
                },
                bastion_type: match value.bastionType {
                    Some(data) => match data.as_str() {
                        "TREASURE" => Some(BastionType::Treasure),
                        "HOUSING" => Some(BastionType::Housing),
                        "STABLES" => Some(BastionType::Stables),
                        "BRIDGE" => Some(BastionType::Bridge),
                        _ => unreachable!(),
                    },
                    None => None,
                },
                forfeit: value.completions.len() == 0,
                time: value.result.unwrap().time,
                timestamp: value.date,
            };

            // in case there are no estimates
            for player in game.players() {
                if let None = elo.get(&player) {
                    elo.insert(player, Player {
                        elo: 1000.0,
                        games: 0,
                    });
                }
            }

            match game.result {
                GameResult::Draw { players } => {
                    let ratings = [elo.get(&players[0]).unwrap().clone(), elo.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    elo.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    elo.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });
                }
                GameResult::Won { winner, loser } => {
                    let rating_winner = elo.get(&winner).unwrap().clone();
                    let rating_loser = elo.get(&loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    elo.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    elo.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });
                }
            }
        }
    }

    let mut player_season = std::collections::HashMap::new();
    let mut names = std::collections::HashMap::new();

    for (season, path) in seasons.iter().skip(0).enumerate() {
        println!("generating for season {}", season + 1);

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            names.insert(value.players[0].uuid.clone(), value.players[0].nickname.clone());
            names.insert(value.players[1].uuid.clone(), value.players[1].nickname.clone());
            let game = Game {
                id: value.id,
                result: {
                    match value.result.clone().unwrap().uuid {
                        None => GameResult::Draw {
                            players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                        },
                        Some(uuid) => GameResult::Won {
                            winner: uuid.clone(),
                            loser: if value.players[0].uuid == uuid {
                                value.players[1].uuid.clone()
                            } else {
                                value.players[0].uuid.clone()
                            }
                        }
                    }
                },
                seed_type: match value.seedType.unwrap().as_str() {
                    "VILLAGE" => SeedType::Village,
                    "DESERT_TEMPLE" => SeedType::DesertTemple,
                    "RUINED_PORTAL" => SeedType::RuinedPortal,
                    "SHIPWRECK" => SeedType::Shipwreck,
                    "BURIED_TREASURE" => SeedType::BuriedTreasure,
                    _ => unreachable!(),
                },
                bastion_type: match value.bastionType {
                    Some(data) => match data.as_str() {
                        "TREASURE" => Some(BastionType::Treasure),
                        "HOUSING" => Some(BastionType::Housing),
                        "STABLES" => Some(BastionType::Stables),
                        "BRIDGE" => Some(BastionType::Bridge),
                        _ => unreachable!(),
                    },
                    None => None,
                },
                forfeit: value.completions.len() == 0,
                time: value.result.unwrap().time,
                timestamp: value.date,
            };

            match game.result {
                GameResult::Draw { players } => { 
                    let ratings = [elo2.get(&players[0]).unwrap().clone(), elo2.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    elo2.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    elo2.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });
                }
                GameResult::Won { winner, loser } => {
                    for player in [winner.clone(), loser.clone()] {
                        if elo.get(&player).unwrap().elo >= 1600.0 && player_season.get(&player).is_none() {
                            player_season.insert(player, PlayerSeason {
                                wins: 0,
                                opponents: vec![],
                            });
                        }
                    }

                    if elo.get(&winner).unwrap().elo >= 1600.0 {
                        let mut player_season = player_season.get_mut(&winner).unwrap();
                        player_season.wins += 1;
                        player_season.opponents.push(elo2.get(&loser).unwrap().elo)
                    }
                    if elo.get(&loser).unwrap().elo >= 1600.0 {
                        let mut player_season = player_season.get_mut(&loser).unwrap();
                        player_season.opponents.push(elo2.get(&winner).unwrap().elo)
                    }

                    let rating_winner = elo2.get(&winner).unwrap().clone();
                    let rating_loser = elo2.get(&loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    elo2.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    elo2.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });
                }
            }
        }
    }

    let mut seasons_in_order = vec![];

    for player in player_season.keys() {
        let season = player_season.get(player).unwrap();
        let name = names.get(player).unwrap();
        seasons_in_order.push((season.wins, season.opponents.len() as u32 - season.wins, season.performance(1000.0, 2000.0), name));
    }

    seasons_in_order.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    for season in seasons_in_order {
        println!("player={} w={} l={} evaluation={}", season.3, season.0, season.1, season.2);
    }
}

fn evaluate_season_properly(uuids: Vec<String>, seasons: Vec<&str>) {
    let (distribution, important) = average_rating_distribution(seasons.clone());

    let mut elo = std::collections::HashMap::new();
    let contents = std::fs::read_to_string("./data/cache").unwrap();
    let lines: Vec<&str> = contents.split("\n").collect();

    for line in lines {
        let parts: Vec<&str> = line.split(" ").collect();
        if parts.len() >= 2 {
            let elo_estimate_value: f64 = parts[1].parse().unwrap();
            elo.insert(parts[0].to_string(), Player {
                elo: elo_estimate_value,
                games: 0,
            });
        }
    }

    let k = 10.0;

    let mut names = std::collections::HashMap::new();

    for (season, path) in seasons.iter().enumerate() {
        println!("season {}", season + 1);
        let mut player_season = std::collections::HashMap::new();

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            names.insert(value.players[0].uuid.clone(), value.players[0].nickname.clone());
            names.insert(value.players[1].uuid.clone(), value.players[1].nickname.clone());
            let game = Game {
                id: value.id,
                result: {
                    match value.result.clone().unwrap().uuid {
                        None => GameResult::Draw {
                            players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                        },
                        Some(uuid) => GameResult::Won {
                            winner: uuid.clone(),
                            loser: if value.players[0].uuid == uuid {
                                value.players[1].uuid.clone()
                            } else {
                                value.players[0].uuid.clone()
                            }
                        }
                    }
                },
                seed_type: match value.seedType.unwrap().as_str() {
                    "VILLAGE" => SeedType::Village,
                    "DESERT_TEMPLE" => SeedType::DesertTemple,
                    "RUINED_PORTAL" => SeedType::RuinedPortal,
                    "SHIPWRECK" => SeedType::Shipwreck,
                    "BURIED_TREASURE" => SeedType::BuriedTreasure,
                    _ => unreachable!(),
                },
                bastion_type: match value.bastionType {
                    Some(data) => match data.as_str() {
                        "TREASURE" => Some(BastionType::Treasure),
                        "HOUSING" => Some(BastionType::Housing),
                        "STABLES" => Some(BastionType::Stables),
                        "BRIDGE" => Some(BastionType::Bridge),
                        _ => unreachable!(),
                    },
                    None => None,
                },
                forfeit: value.completions.len() == 0,
                time: value.result.unwrap().time,
                timestamp: value.date,
            };

            match game.result {
                GameResult::Draw { players } => { 
                    let ratings = [elo.get(&players[0]).unwrap().clone(), elo.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    elo.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    elo.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });
                }
                GameResult::Won { winner, loser } => {
                    for player in [winner.clone(), loser.clone()] {
                        if important.contains(&player) && player_season.get(&player).is_none() {
                            player_season.insert(player, PlayerSeason {
                                wins: 0,
                                opponents: vec![],
                            });
                        }
                    }

                    if important.contains(&winner) {
                        let mut player_season = player_season.get_mut(&winner).unwrap();
                        player_season.wins += 1;
                        player_season.opponents.push(elo.get(&loser).unwrap().elo)
                    }
                    if important.contains(&loser) {
                        let mut player_season = player_season.get_mut(&loser).unwrap();
                        player_season.opponents.push(elo.get(&winner).unwrap().elo)
                    }

                    let rating_winner = elo.get(&winner).unwrap().clone();
                    let rating_loser = elo.get(&loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    elo.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    elo.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });
                }
            }
        }

        let mut seasons_in_order = vec![];

        for player in player_season.keys() {
            let season = player_season.get(player).unwrap();
            let name = names.get(player).unwrap();
            seasons_in_order.push((season.wins, season.opponents.len() as u32 - season.wins, season.proper_performance(&distribution), name));
        }

        seasons_in_order.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());

        for season in seasons_in_order {
            println!("player={} w={} l={} evaluation={}", season.3, season.0, season.1, season.2);
        }
    }
}

fn average_rating_distribution(seasons: Vec<&str>) -> (std::collections::HashMap::<i32, f64>, std::collections::HashSet::<String>) {
    let mut elo = std::collections::HashMap::new();

    let mut distribution = std::collections::HashMap::new();
    let mut important = std::collections::HashSet::new();

    let contents = std::fs::read_to_string("./data/cache").unwrap();
    let lines: Vec<&str> = contents.split("\n").collect();

    for line in lines {
        let parts: Vec<&str> = line.split(" ").collect();
        if parts.len() >= 2 {
            let elo_estimate_value: f64 = parts[1].parse().unwrap();
            elo.insert(parts[0].to_string(), Player {
                elo: elo_estimate_value,
                games: 0,
            });
        }
    }

    let k = 10.0;

    for (season, path) in seasons.iter().enumerate() {
        println!("generating for season {}", season + 1);

        let mut season_average = std::collections::HashMap::new();

        let file = File::open(format!("./data/{path}")).unwrap();
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let actual_line = line.unwrap();
            let value: GameInput = match serde_json::from_str(&actual_line) {
                Ok(result) => result,
                Err(_) => continue,
            }; 
            if value.r#type != 2 || value.decayed { continue; }
            if let None = value.seedType { continue; }
            let game = Game {
                id: value.id,
                result: {
                    match value.result.clone().unwrap().uuid {
                        None => GameResult::Draw {
                            players: [value.players[0].uuid.clone(), value.players[1].uuid.clone()],
                        },
                        Some(uuid) => GameResult::Won {
                            winner: uuid.clone(),
                            loser: if value.players[0].uuid == uuid {
                                value.players[1].uuid.clone()
                            } else {
                                value.players[0].uuid.clone()
                            }
                        }
                    }
                },
                seed_type: match value.seedType.unwrap().as_str() {
                    "VILLAGE" => SeedType::Village,
                    "DESERT_TEMPLE" => SeedType::DesertTemple,
                    "RUINED_PORTAL" => SeedType::RuinedPortal,
                    "SHIPWRECK" => SeedType::Shipwreck,
                    "BURIED_TREASURE" => SeedType::BuriedTreasure,
                    _ => unreachable!(),
                },
                bastion_type: match value.bastionType {
                    Some(data) => match data.as_str() {
                        "TREASURE" => Some(BastionType::Treasure),
                        "HOUSING" => Some(BastionType::Housing),
                        "STABLES" => Some(BastionType::Stables),
                        "BRIDGE" => Some(BastionType::Bridge),
                        _ => unreachable!(),
                    },
                    None => None,
                },
                forfeit: value.completions.len() == 0,
                time: value.result.unwrap().time,
                timestamp: value.date,
            };

            // in case there are no estimates
            for player in game.players() {
                if let None = elo.get(&player) {
                    elo.insert(player.clone(), Player {
                        elo: 1000.0,
                        games: 0,
                    });
                }
                if let Some(rating) = elo.get(&player) {
                    if rating.elo > 1600.0 {
                        important.insert(player);
                    }
                }
            }
            for player in game.players() {
                if let None = season_average.get(&player) {
                    season_average.insert(player, [0.0, 0.0]);
                }
            }

            match game.result {
                GameResult::Draw { players } => {
                    let ratings = [elo.get(&players[0]).unwrap().clone(), elo.get(&players[1]).unwrap().clone()];
                    let probability = 1.0 / (1.0 + 10.0_f64.powf((ratings[1].elo - ratings[0].elo) / 400.0));
                    let change = k * (0.5 - probability);
                    elo.insert(players[0].clone(), Player {
                        elo: ratings[0].elo + change,
                        games: ratings[0].games + 1,
                    });
                    elo.insert(players[1].clone(), Player {
                        elo: ratings[1].elo - change,
                        games: ratings[1].games + 1,
                    });

                    let mut player_average = season_average.get_mut(&players[0]).unwrap();
                    player_average[0] += ratings[0].elo + change;
                    player_average[1] += 1.0;
                    player_average = season_average.get_mut(&players[1]).unwrap();
                    player_average[0] += ratings[1].elo - change;
                    player_average[1] += 1.0;
                }
                GameResult::Won { winner, loser } => {
                    let rating_winner = elo.get(&winner).unwrap().clone();
                    let rating_loser = elo.get(&loser).unwrap().clone();
                    let probability_winner = 1.0 / (1.0 + 10.0_f64.powf((rating_loser.elo - rating_winner.elo) / 400.0));
                    let winner_change = k * (1.0 - probability_winner);

                    elo.insert(winner.clone(), Player {
                        elo: rating_winner.elo + winner_change,
                        games: rating_winner.games + 1,
                    });
                    elo.insert(loser.clone(), Player {
                        elo: rating_loser.elo - winner_change,
                        games: rating_loser.games + 1,
                    });

                    let mut player_average = season_average.get_mut(&winner).unwrap();
                    player_average[0] += rating_winner.elo + winner_change;
                    player_average[1] += 1.0;
                    player_average = season_average.get_mut(&loser).unwrap();
                    player_average[0] += rating_loser.elo - winner_change;
                    player_average[1] += 1.0;
                }
            }
        }

        for player in season_average.keys() {
            let season = season_average.get(player).unwrap();
            let average = (season[0] / season[1]).round() as i32;
            let previous = distribution.get_mut(&average);
            match previous {
                None => {
                    distribution.insert(average, 1.0);
                },
                Some(value) => {
                    *value += 1.0;
                }
            }
        }
    }

    let mut output = std::collections::HashMap::new();

    for strength in distribution.keys() {
        let frequency = distribution.get(&strength).unwrap();
        if *frequency >= 8.0 {
            output.insert(*strength, *frequency); 
        } else {
            for i in -4..=4 {
                let mut multiplier = [1.0 / 45.0, 2.0 / 45.0, 3.0 / 45.0, 4.0 / 45.0, 5.0 / 45.0, 6.0 / 45.0, 7.0 / 45.0, 8.0 / 45.0, 9.0 / 45.0];
                if *strength > 1000 {
                    let previous = output.get(&(*strength - i)).unwrap_or(&0.0);
                    output.insert(*strength - i, *frequency * multiplier[(i + 4) as usize] + previous);
                } else {
                    let previous = output.get(&(*strength + i)).unwrap_or(&0.0);
                    output.insert(*strength + i, *frequency * multiplier[(i + 4) as usize] + previous);
                }
            }
        }
    }

    for i in 0..=2000 {
        let value = output.get(&i); 
        match value {
            None => {
                println!("{i}\t0");
            }
            Some(amount) => {
                println!("{i}\t{amount}");
            }
        }
    }

    (output, important)
}

fn main() -> io::Result<()> {
    let seasons = vec![
        "season_1_20260120_024355.jsonl",
        "season_2_20260120_024453.jsonl",
        "season_3_20260120_024539.jsonl", 
        "season_4_20260120_024646.jsonl",
        "season_5_20260120_024814.jsonl",
        "season_6_20260120_024942.jsonl",
        "season_7_20260120_025141.jsonl",
        "season_8_20260120_025544.jsonl",
        "season_9_20260120_032706.jsonl",
        "season_10_20260612_070659.jsonl",  
        "season_11_20260904_070342.jsonl",
        "season_12_20261212_050003.jsonl",
    ];
    let cache_file_path = "./data/cache";
    
    //evaluate_season(vec![], seasons.clone());
    evaluate_season_properly(vec![], seasons.clone());

    // TODO: complain if cache file doesn't match current seasons

    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "loop" {
        if args.len() == 2 {
            println!("second argument must be number of loops");
            return Ok(());
        }
        let loops: u32 = match args[2].trim().parse() {
            Ok(num) => num,
            Err(_) => 0,
        };
        elo_estimation_loops(loops, cache_file_path, seasons);
    } else if args.len() > 1 && args[1] == "graph" {
        let mut uuids = vec![];
        for i in 2..args.len() {
            uuids.push(args[i].clone());
        }
        generate_graphs(uuids, seasons);
    } else if args.len() > 1 && args[1] == "compare" {
        if args.len() < 4 {
            println!("specify two players");
            return Ok(());
        }
        who_is_better([&args[2], &args[3]]);
    } else {
        println!("valid commands are loop and graph");
        return Ok(());
    }

    Ok(())
}
