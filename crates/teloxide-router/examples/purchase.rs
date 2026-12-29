//! A short checkout dialogue: /start asks for a name, the bot offers products
//! as inline buttons, and the callback finishes the order. /cancel resets it.

use teloxide::{
    Bot,
    dispatching::dialogue::{Dialogue, InMemStorage},
    prelude::*,
    types::{InlineKeyboardButton, InlineKeyboardMarkup},
    utils::command::BotCommands,
};
use teloxide_router::{self as txr, RouterExt};

type Storage = InMemStorage<Step>;
type StepDialogue = Dialogue<Step, Storage>;

txr::router!(ROUTER, dialogue = StepDialogue);

#[derive(BotCommands, Clone)]
#[command(rename_rule = "lowercase")]
enum Cmd {
    Start,
    Cancel,
}

#[derive(Clone, Default)]
enum Step {
    #[default]
    Start,
    ReceiveName,
    ReceiveProduct {
        name: String,
    },
}

fn is_text(msg: Message) -> bool {
    msg.text().is_some()
}

#[txr::message(ROUTER, command = Cmd::Start)]
async fn start(bot: Bot, msg: Message, dialogue: StepDialogue) -> txr::Result {
    dialogue.update(Step::ReceiveName).await?;
    bot.send_message(msg.chat.id, "What is your name?").await?;
    Ok(())
}

#[txr::message(ROUTER, command = Cmd::Cancel)]
async fn cancel(bot: Bot, msg: Message, dialogue: StepDialogue) -> txr::Result {
    dialogue.reset().await?;
    bot.send_message(msg.chat.id, "Cancelled. Send /start to begin.")
        .await?;
    Ok(())
}

#[txr::message(ROUTER, state = Step::ReceiveName, filter = is_text)]
async fn receive_name(bot: Bot, msg: Message, dialogue: StepDialogue) -> txr::Result {
    let name = msg.text().unwrap_or_default().to_owned();
    dialogue
        .update(Step::ReceiveProduct { name: name.clone() })
        .await?;
    bot.send_message(msg.chat.id, format!("{name}, pick a product:"))
        .reply_markup(InlineKeyboardMarkup::new([[
            InlineKeyboardButton::callback("Apple", "Apple"),
            InlineKeyboardButton::callback("Banana", "Banana"),
        ]]))
        .await?;
    Ok(())
}

#[txr::callback_query(ROUTER, state = Step::ReceiveProduct { name })]
async fn receive_product(
    bot: Bot,
    q: CallbackQuery,
    dialogue: StepDialogue,
    name: String,
) -> txr::Result {
    let product = q.data.as_deref().unwrap_or("something");
    bot.answer_callback_query(q.id).await?;
    bot.send_message(
        dialogue.chat_id(),
        format!("{name}, {product} is on the way. Send /start to order again."),
    )
    .await?;
    dialogue.reset().await?;
    Ok(())
}

#[txr::message(ROUTER)]
async fn retry(bot: Bot, msg: Message, step: Step) -> txr::Result {
    let hint = match step {
        Step::Start => "Send /start to begin.",
        Step::ReceiveName => "Please send your name as text.",
        Step::ReceiveProduct { .. } => "Please tap a product button.",
    };
    bot.send_message(msg.chat.id, hint).await?;
    Ok(())
}

#[tokio::main]
async fn main() {
    let bot = Bot::from_env();
    let handler = txr::entry().include_router(&ROUTER);
    Dispatcher::builder(bot, handler)
        .dependencies(teloxide::dptree::deps![Storage::new()])
        .build()
        .dispatch()
        .await;
}
