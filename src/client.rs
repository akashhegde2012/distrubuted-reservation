use std::io::{self, Write};
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use std::io::ErrorKind;
use clap::{Parser, Subcommand};
use shell_words;

pub mod message;
use message::{
    RequestType, QueryRequest, QueryResponse, Booking, BookingResponse,
    Update, UpdateResponse, Day, MonitoringUpdate,
};

// Creating a CLI interface using clap package
#[derive(Parser, Debug)]
#[command(name = "Facility CLI", about = "A UDP client for facility booking system")]
struct Cli {
    #[arg(short, long, default_value = "127.0.0.1:5000")]
    server: String,

    #[command(subcommand)]
    command: Option<Commands>,  // Make command optional
}

#[derive(Subcommand, Debug)]
enum Commands {
    Query {
        #[arg(short, long)]
        name: String,
        #[arg(short, long)]
        days: Vec<String>,
    },
    Book {
        #[arg(long)]
        name: String,
        #[arg(short, long)]
        day: String,
        #[arg(short, long)]
        start_time: String,  // Can be slot number (0-16) or time format (08:00-16:00)
        #[arg(long)]
        num_slots: u8,
        #[arg(short, long)]
        user_id: u8,
    },
    Update {
        #[arg(short, long)]
        confirmation_id: u8,
        #[arg(short, long)]
        offset: i8,
    },
    Monitor {
        #[arg(short, long)]
        duration: u32,
    },
    GetFacilities,
}

// Parse start_time - can be either a slot number (0-16) or time string (8:00 AM - 4:00 PM)
fn parse_start_time(input: &str) -> Result<u8, String> {
    // Try to parse as a number first
    if let Ok(slot) = input.parse::<u8>() {
        if slot <= 16 {
            return Ok(slot);
        } else {
            return Err(format!("Slot number must be between 0 and 16. Got: {}", slot));
        }
    }
    
    // Otherwise, parse as time string
    let time_map = [
        ("08:00", 0), ("8:00", 0),
        ("08:30", 1), ("8:30", 1),
        ("09:00", 2), ("9:00", 2),
        ("09:30", 3), ("9:30", 3),
        ("10:00", 4),
        ("10:30", 5),
        ("11:00", 6),
        ("11:30", 7),
        ("12:00", 8),
        ("12:30", 9),
        ("13:00", 10), ("1:00", 10),
        ("13:30", 11), ("1:30", 11),
        ("14:00", 12), ("2:00", 12),
        ("14:30", 13), ("2:30", 13),
        ("15:00", 14), ("3:00", 14),
        ("15:30", 15), ("3:30", 15),
        ("16:00", 16), ("4:00", 16),
    ];
    
    for (t, slot) in &time_map {
        if *t == input {
            return Ok(*slot);
        }
    }
    
    Err(format!(
        "Invalid time '{}'. Use either:\n  - Slot number (0-16)\n  - Time format (8:00 to 16:00 in 30-minute slots)", 
        input
    ))
}

fn main() {
    // Parse initial CLI args to get server address
    let initial_cli = Cli::parse();
    let server_address = initial_cli.server;
    
    // If a command was provided on the command line, execute it and exit
    if let Some(command) = initial_cli.command {
        let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut req_id: u8 = 0;
        
        execute_command(&socket, &server_address, &mut req_id, command);
        return;
    }
    
    // Otherwise, start interactive mode
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();

    let mut req_id: u8 = 0;

    println!("Facility CLI started.");
    println!("Connected to server: {}", server_address);
    println!("\nAvailable commands:");
    println!("  query --name Facility --days Monday Tuesday");
    println!("  book --name Facility --day Monday --start-time 14:00 --num-slots 2 --user-id 5");
    println!("  book --name Facility --day Monday --start-time 8 --num-slots 2 --user-id 5");
    println!("  update --confirmation-id 3 --offset 1");
    println!("  monitor --duration 10");
    println!("  get-facilities");
    println!("\nTime slots: 8:00 AM to 4:00 PM (slots 0-16) in 30-minute increments");
    println!("Type `quit` or `exit` to close.\n");

    loop {
        print!("> ");
        io::stdout().flush().unwrap();

        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();
        let input = input.trim();

        if input.eq_ignore_ascii_case("quit") || input.eq_ignore_ascii_case("exit") {
            println!("Exiting Facility CLI...");
            break;
        }

        if input.is_empty() {
            continue;
        }

        let args = match shell_words::split(input) {
            Ok(a) => a,
            Err(_) => {
                eprintln!("Invalid input format.");
                continue;
            }
        };

        let args_with_bin = std::iter::once("cli").chain(args.iter().map(|s| s.as_str()));
        let cli = match Cli::try_parse_from(args_with_bin) {
            Ok(cli) => cli,
            Err(err) => {
                eprintln!("{}", err);
                continue;
            }
        };

        // Execute the command if provided
        if let Some(command) = cli.command {
            execute_command(&socket, &server_address, &mut req_id, command);
        }
    }
}

fn execute_command(socket: &UdpSocket, server_address: &str, req_id: &mut u8, command: Commands) {
    match command {
        Commands::Query { name, days } => {
            handle_query(socket, server_address, req_id, name, days);
        }
        Commands::Book { name, day, start_time, num_slots, user_id } => {
            match parse_start_time(&start_time) {
                Ok(start_slot) => {
                    handle_book(socket, server_address, req_id, name, day, start_slot, num_slots, user_id);
                }
                Err(e) => {
                    eprintln!("Error: {}", e);
                }
            }
        }
        Commands::Update { confirmation_id, offset } => {
            handle_update(socket, server_address, req_id, confirmation_id, offset);
        }
        Commands::Monitor { duration } => {
            handle_monitor(socket, server_address, req_id, duration);
        }
        Commands::GetFacilities => {
            handle_get_facilities(socket, server_address, req_id);
        }
    }
}

//
// Command Handlers
//

// handles the query operaiton
fn handle_query(socket: &UdpSocket, server: &str, req_id: &mut u8, name: String, days: Vec<String>) {
    let days: Vec<Day> = days.iter().map(|d: &String| Day::from(d.as_str())).collect();
    let req = QueryRequest { name: name.clone(), days: days.clone() };

    *req_id = req_id.wrapping_add(1);
    let mut output_stream = vec![RequestType::QUERY as u8, *req_id];
    req.serialize(&mut output_stream);

    let mut buf = [0; 1024];
    let num_bytes = wait_for_response(socket, server, &mut buf, &output_stream, *req_id);
    if let Some(num_bytes) = num_bytes {
        let mut pos = 2;
        let resp = QueryResponse::deserialize(&buf[..num_bytes], &mut pos);
        for (i, day) in days.iter().enumerate() {
            if resp.availaible.len() == 0 {
                println!("No such facility '{}' found, check the list using get-facilities.", name.clone());
                continue;
            }
            let record = message::Record(resp.availaible[i * 16..i * 16 + 16].try_into().unwrap());
            println!("{}, \n{}", day, record);
        }
    } else {
        eprintln!("No response for Query after retries.");
    }
}

// handles the booking operation
fn handle_book(socket: &UdpSocket, server: &str, req_id: &mut u8, name: String, day: String, start_slot: u8, num_slots: u8, user_id: u8) {
    let booking = Booking {
        facility_name: name,
        day: Day::from(day.as_str()),
        start_slot,
        num_slots,
        user_id,
    };

    *req_id = req_id.wrapping_add(1);
    let mut output_stream = vec![RequestType::BOOK as u8, *req_id];
    booking.serialize(&mut output_stream);

    let mut buf = [0; 1024];
    let num_bytes = wait_for_response(socket, server, &mut buf, &output_stream, *req_id);
    if let Some(num_bytes) = num_bytes {
        let mut pos = 2;
        let resp = BookingResponse::deserialize(&buf[..num_bytes], &mut pos);
        println!("Booking Response: {:?}", resp);
    } else {
        eprintln!("No response for Booking after retries.");
    }
}

// handles the update operation
fn handle_update(socket: &UdpSocket, server: &str, req_id: &mut u8, confirmation_id: u8, offset: i8) {
    let update = Update { confirmation_id, offset };

    *req_id = req_id.wrapping_add(1);
    let mut output_stream = vec![RequestType::UPDATE as u8, *req_id];
    update.serialize(&mut output_stream);

    let mut buf = [0; 1024];
    let num_bytes = wait_for_response(socket, server, &mut buf, &output_stream, *req_id);
    if let Some(num_bytes) = num_bytes {
        let mut pos = 2;
        let resp = UpdateResponse::deserialize(&buf[..num_bytes], &mut pos);
        println!("Update Response: {:?}", resp);
    } else {
        eprintln!("No response for Update after retries.");
    }
}

// handles the monitoring operation
fn handle_monitor(socket: &UdpSocket, server: &str, req_id: &mut u8, duration: u32) {
    let start = Instant::now();
    println!("Monitoring for {} seconds...", duration);

    *req_id = req_id.wrapping_add(1);
    let mut output_stream = vec![RequestType::MONITOR as u8, *req_id];
    let monitor = message::Monitor { duration };
    monitor.serialize(&mut output_stream);
    socket.send_to(&output_stream, server).unwrap();

    let mut buf = [0u8; 1024];
    while start.elapsed() < Duration::from_secs(duration as u64) {
        match socket.recv_from(&mut buf) {
            Ok((num_bytes, _)) => {
                let mut pos = 0;
                let update_msg = MonitoringUpdate::deserialize(&buf[..num_bytes], &mut pos);
                println!("Facility: {}\n{}", update_msg.facility_name, update_msg.record);
            }
            Err(ref e) if e.kind() == ErrorKind::TimedOut => continue,
            Err(e) => eprintln!("UDP receive error: {}", e),
        }
    }

    *req_id = req_id.wrapping_add(1);
    let mut stop_stream = vec![RequestType::MONITOR as u8, *req_id];
    let stop = message::Monitor { duration: 0 };
    stop.serialize(&mut stop_stream);
    socket.send_to(&stop_stream, server).unwrap();

    println!("Monitoring ended.");
}

pub fn handle_get_facilities(socket: &UdpSocket, server: &str, req_id: &mut u8) {
    *req_id = req_id.wrapping_add(1);
    let output_stream = vec![RequestType::GetFacilities as u8, *req_id];
    socket.send_to(&output_stream, server).unwrap();
    let mut buf = [0; 1024];
    let num_bytes = wait_for_response(socket, server, &mut buf, &output_stream, *req_id);
    match num_bytes {
        None => {
            eprintln!("No response for GetFacilities after retries.");
            return;
        }
        Some(n) => {
            let facilities: String = String::from_utf8(buf[2..n].to_vec()).unwrap();
            println!("Available Facilities: {}", facilities);
        },
    };
}

// Helper functio to drop the packet if req_id does not match or resend the request if timeout occurs
fn wait_for_response(
    socket: &UdpSocket,
    server: &str,
    buf: &mut [u8],
    output_stream: &[u8],
    current_req_id: u8,
) -> Option<usize> {
    let max_retries = 5;
    for attempt in 1..=max_retries {
        socket.send_to(output_stream, server).unwrap();
        println!("Sent request (attempt {})", attempt);

        loop {
            match socket.recv_from(buf) {
                Ok((bytes, _)) => {
                    if bytes < 2 {
                        continue;
                    }
                    let resp_req_id = buf[1];
                    if resp_req_id != current_req_id {
                        continue;
                    }
                    return Some(bytes);
                }
                Err(ref e) if e.kind() == ErrorKind::TimedOut => {
                    println!("*** Timeout waiting for response (attempt {})", attempt);
                    break; // resend
                }
                Err(e) => {
                    eprintln!("I/O error: {}", e.kind());
                    return None;
                }
            }
        }
    }

    None
}