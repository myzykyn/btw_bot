use dotenvy::dotenv;
use image::{ImageOutputFormat, Rgb, RgbImage};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use serenity::model::id::GuildId;
use serenity::model::prelude::command::Command;

use serenity::{
    async_trait,
    model::{
        gateway::Ready,
        interactions::{
            application_command::{ApplicationCommandInteraction, ApplicationCommandOptionType},
            Interaction, InteractionResponseType,
        },
    },
    prelude::*,
};
use std::{env, io::Cursor};

struct Handler;

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        println!("{} is connected!", ready.user.name);

        Command::create_global_application_command(&ctx.http, |command| {
            command.name("ping").description("Replies with Pong!")
        })
        .await
        .unwrap();

        let guild_id = serenity::model::id::GuildId(1272498866666606636); // Pon aquí el ID de tu servidor

        guild_id
            .create_application_command(&ctx.http, |command| {
                command
                    .name("mygit")
                    .description("Shows GitHub stats for a user")
                    .create_option(|opt| {
                        opt.name("username")
                            .description("GitHub username")
                            .kind(ApplicationCommandOptionType::String)
                            .required(true)
                    })
            })
            .await
            .unwrap();

        /*Command::create_global_application_command(&ctx.http, |command| {
            command
                .name("mygit")
                .description("Shows GitHub stats for a user")
                .create_option(|opt| {
                    opt.name("username")
                        .description("GitHub username")
                        .kind(ApplicationCommandOptionType::String)
                        .required(true)
                })
        })
        .await
        .unwrap();*/
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        if let Interaction::ApplicationCommand(command) = interaction {
            match command.data.name.as_str() {
                "ping" => {
                    let _ = command
                        .create_interaction_response(&ctx.http, |response| {
                            response
                                .kind(InteractionResponseType::ChannelMessageWithSource)
                                .interaction_response_data(|msg| msg.content("Pong!"))
                        })
                        .await;
                }
                "mygit" => {
                    if let Some(username) = command
                        .data
                        .options
                        .get(0)
                        .and_then(|opt| opt.value.as_ref())
                        .and_then(|v| v.as_str())
                    {
                        let _ = handle_mygit(&ctx, &command, username).await;
                    } else {
                        let _ = command
                            .create_interaction_response(&ctx.http, |response| {
                                response
                                    .kind(InteractionResponseType::ChannelMessageWithSource)
                                    .interaction_response_data(|msg| {
                                        msg.content("You must provide a GitHub username.")
                                    })
                            })
                            .await;
                    }
                }
                _ => {}
            }
        }
    }
}

#[tokio::main]
async fn main() {
    dotenv().ok();
    let token = env::var("DISCORD_TOKEN").expect("DISCORD_TOKEN not found");
    let intents = GatewayIntents::non_privileged();

    let mut client = Client::builder(token, intents)
        .event_handler(Handler)
        .await
        .expect("Error creating client");

    if let Err(why) = client.start().await {
        eprintln!("Client error: {:?}", why);
    }
}

async fn handle_mygit(
    ctx: &Context,
    command: &ApplicationCommandInteraction,
    github_user: &str,
) -> serenity::Result<()> {
    // Fetch GitHub REST API
    let url = format!("https://api.github.com/users/{}", github_user);
    let client = reqwest::Client::new();
    let res = client
        .get(&url)
        .header("User-Agent", "discord-bot")
        .send()
        .await;

    let response = match res {
        Ok(r) => r,
        Err(_) => {
            command
                .create_interaction_response(&ctx.http, |response| {
                    response
                        .kind(InteractionResponseType::ChannelMessageWithSource)
                        .interaction_response_data(|msg| {
                            msg.content("Error fetching data from GitHub.")
                        })
                })
                .await?;
            return Ok(());
        }
    };

    if response.status() != 200 {
        command
            .create_interaction_response(&ctx.http, |response| {
                response
                    .kind(InteractionResponseType::ChannelMessageWithSource)
                    .interaction_response_data(|msg| {
                        msg.content(format!("User '{}' not found on GitHub.", github_user))
                    })
            })
            .await?;
        return Ok(());
    }

    let json: serde_json::Value = response.json().await.unwrap();

    let name = json["name"].as_str().unwrap_or("No name");
    let public_repos = json["public_repos"].as_u64().unwrap_or(0);
    let followers = json["followers"].as_u64().unwrap_or(0);
    let following = json["following"].as_u64().unwrap_or(0);
    let bio = json["bio"].as_str().unwrap_or("No bio");
    let html_url = json["html_url"].as_str().unwrap_or("");
    let avatar_url = json["avatar_url"].as_str().unwrap_or("");

    // --- GraphQL API for contributions ---
    let gh_token = match env::var("GITHUB_TOKEN") {
        Ok(t) => t,
        Err(_) => {
            command
                .create_followup_message(&ctx.http, |msg| {
                    msg.content("GITHUB_TOKEN not found in environment.")
                })
                .await?;
            return Ok(());
        }
    };

    let query = r#"
        query($login: String!) {
            user(login: $login) {
              contributionsCollection {
                contributionCalendar {
                  totalContributions
                  weeks {
                    contributionDays {
                      contributionCount
                      color
                    }
                  }
                }
              }
            }
        }
    "#;

    let variables = serde_json::json!({
        "login": github_user,
    });

    let body = serde_json::json!({ "query": query, "variables": variables });

    let gql_res = client
        .post("https://api.github.com/graphql")
        .header(USER_AGENT, "discord-bot")
        .header(CONTENT_TYPE, "application/json")
        .header(AUTHORIZATION, format!("Bearer {}", gh_token))
        .json(&body)
        .send()
        .await;
    let gql_json: serde_json::Value = match gql_res {
        Ok(r) => r.json().await.unwrap_or_default(),
        Err(_) => {
            command
                .create_followup_message(&ctx.http, |msg| {
                    msg.content("Error fetching data from GitHub GraphQL.")
                })
                .await?;
            return Ok(());
        }
    };

    let calendar = match gql_json
        .get("data")
        .and_then(|d| d.get("user"))
        .and_then(|u| u.get("contributionsCollection"))
        .and_then(|c| c.get("contributionCalendar"))
    {
        Some(c) => c,
        None => {
            command
                .create_followup_message(&ctx.http, |msg| {
                    msg.content("Could not fetch contribution calendar.")
                })
                .await?;
            return Ok(());
        }
    };
    let total_contributions = calendar["totalContributions"].as_u64().unwrap_or(0);
    let empty_weeks = Vec::new();
    let weeks = calendar["weeks"].as_array().unwrap_or(&empty_weeks);

    // --- Generate PNG image in memory ---
    let cell_size = 16u32;
    let gap = 2u32;
    let rows = 7u32;
    let cols = weeks.len() as u32;
    let width = cols * (cell_size + gap) + gap;
    let height = rows * (cell_size + gap) + gap;

    let mut img = RgbImage::new(width, height);

    for (col, week) in weeks.iter().enumerate() {
        let empty_days = Vec::new();
        let days = week["contributionDays"].as_array().unwrap_or(&empty_days);
        for (row, day) in days.iter().enumerate() {
            let x = (col as u32) * (cell_size + gap) + gap;
            let y = (row as u32) * (cell_size + gap) + gap;
            let color_hex = day["color"].as_str().unwrap_or("#ADADAD");
            let rgb = hex_to_rgb(color_hex);
            for dx in 0..cell_size {
                for dy in 0..cell_size {
                    img.put_pixel(x + dx, y + dy, rgb);
                }
            }
        }
    }

    // Convert image to PNG buffer
    let mut buf = Vec::new();
    let mut cursor = Cursor::new(&mut buf);
    img.write_to(&mut cursor, ImageOutputFormat::Png).unwrap();

    // Respond with embed and file
    command
        .create_interaction_response(&ctx.http, |response| {
            response
                .kind(InteractionResponseType::ChannelMessageWithSource)
                .interaction_response_data(|msg| {
                    msg.embed(|e| {
                        e.title(name)
                            .url(html_url)
                            .thumbnail(avatar_url)
                            .field("Public repos", public_repos, true)
                            .field("Followers", followers, true)
                            .field("Following", following, true)
                            .field("Bio", bio, false)
                            .field("Contributions (last year)", total_contributions, false)
                    })
                })
        })
        .await?;

    // Send the panel image as a followup
    command
        .create_followup_message(&ctx.http, |msg| msg.add_file((buf.as_slice(), "panel.png")))
        .await?;

    Ok(())
}

// --- HEX to RGB ---
fn hex_to_rgb(hex: &str) -> Rgb<u8> {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(235);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(237);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(240);
        Rgb([r, g, b])
    } else {
        Rgb([235, 237, 240])
    }
}
