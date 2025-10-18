use std::{collections::HashMap, net::{SocketAddr, UdpSocket}, thread, time::Duration};
pub mod message;
use message::{FacilityRecord, RequestType, QueryRequest, QueryResponse, Booking, BookingResponse, Update, UpdateResponse, Monitor, MonitoringUpdate};
use clap::{Parser};

// The main server program which handles all the requests from the client
// This server implements At-Most-Once semantics for update requests using a history hashmap to store previous responses
// and filtering for monitoring requests to avoid sending duplicate updates to the same client

#[derive(Parser, Debug)]
#[command(name = "Facility Server", about = "A UDP server for facility booking system")]
struct Cli {
    #[arg(short, long, default_value = "0")]
    duration: u64,
}

fn main() {

    let cli = Cli::parse();
    // this is the delay duration for the server to respond to requests to simulate loss of packets
    let duration: Duration = Duration::from_secs(cli.duration as u64);
    // the history hashmap is used to store the responses to update requests to handle duplicate requests
    let mut history: HashMap<(u8, u8), Vec<u8>> = HashMap::new();
    // Initialize facilities
    let mut all_facilities: HashMap<String, FacilityRecord> = HashMap::new();
    all_facilities.insert(String::from("facility1"), FacilityRecord::new());
    all_facilities.insert(String::from("facility2"), FacilityRecord::new());
    all_facilities.insert(String::from("facility3"), FacilityRecord::new());
    let socket: UdpSocket = UdpSocket::bind("0.0.0.0:5000").unwrap();
    // Counter to generate unique confirmation ids for bookings
    let mut booking_counter: u8 = 0;
    // HashMap to store bookings with confirmation id as key
    let mut booking_list:HashMap<u8, Booking> = HashMap::new();
    // List of clients who have requested monitoring updates
    let mut monitoring_clients: Vec<SocketAddr> = Vec::new();

    println!("server running on 5000");
    let mut buf:[u8;1024] = [0; 1024];

    loop {
        let bytes: usize;
        let addr: SocketAddr;
        println!("Waiting for request...");
        match socket.recv_from(&mut buf) {
            Ok((num_bytes, src_addr)) => {
                // Success: data received
                bytes = num_bytes;
                addr = src_addr;
            }
            Err(e) => {
                // Other I/O error
                eprintln!("An I/O error occurred: {}", e.kind());
                continue;
            }
        }

        // the pos variable to keep track of the current position in the buffer while deserializing
        let mut pos = 0;
        // the header consists of request type and request id
        let request_type: RequestType = RequestType::from(buf[pos]);
        println!("type is {:?}", request_type);
        pos = pos + 1;
        let req_id: u8 = buf[pos];
        println!("req id is {}", req_id);
        pos = pos + 1;        
        match request_type {
            

            RequestType::QUERY => {
                let req1: QueryRequest = QueryRequest::deserialize(&buf[..bytes], &mut pos);
                let mut availaiblilty: Vec<u8> = Vec::new();
                let facility = all_facilities.get(&req1.name); // handle error
                let facility = match facility {
                    Some(fac) => fac,
                    None => {
                        // return error message if facility not found, with an empty vector
                        let mut query_response: QueryResponse = QueryResponse { name: req1.name, availaible: vec![] };
                        let mut output_stream = vec![RequestType::QUERY as u8];
                        output_stream.push(req_id);
                        query_response.serialize(&mut output_stream);
                        socket.send_to(&output_stream, addr).unwrap();
                        println!("Sent error response for unknown facility");
                        continue;
                    }
                };
                for day in req1.days {
                    availaiblilty.append(&mut facility[day].to_vec());
                }
                // Create Response
                let mut query_response: QueryResponse = QueryResponse { name: req1.name, availaible: availaiblilty };
                let mut output_stream = vec![RequestType::QUERY as u8];
                // respond with same request id
                output_stream.push(req_id);
                // serialize the structure
                query_response.serialize(&mut output_stream);
                thread::sleep(Duration::from_secs(duration.as_secs()));
                socket.send_to(&output_stream, addr).unwrap();
                println!("Sent Successful query response");
            }

            RequestType::BOOK => {
                let booking: Booking = Booking::deserialize(&buf[..bytes], &mut pos);
                let facility = all_facilities.get_mut(&booking.facility_name);
                match facility {
                    Some(record) => {
                        // This function checks if the slots are availaible and books them if they are
                        let booking_status = record.is_slot_availaible(booking.day, booking.start_slot, booking.num_slots, booking.user_id);
                        // check if booking was successful
                        match booking_status {
                            true => {
                                booking_counter += 1;
                                booking_list.insert(booking_counter, booking.clone());
                                let booking_response: BookingResponse = BookingResponse { success: true, message: "Booking Successful".to_string(), confirmation_id: booking_counter };
                                let mut output_stream = vec![RequestType::BOOK as u8];
                                output_stream.push(req_id);
                                booking_response.serialize(&mut output_stream);
                                thread::sleep(Duration::from_secs(duration.as_secs()));
                                socket.send_to(&output_stream, addr).unwrap();
                                println!("Sent Successful booking response");

                                output_stream = Vec::new();
                                // send updates to the monitoring clients about the booking
                                let monitoring_update: MonitoringUpdate = MonitoringUpdate { facility_name: booking.facility_name.clone(), record: record.clone() };
                                monitoring_update.serialize(&mut output_stream);
                                for addr in &monitoring_clients {
                                    socket.send_to(&output_stream, addr).unwrap();
                                    println!("Sent monitoring update to {:?}", addr);
                                }
                            },
                            false => {
                                // error if booking unavailable
                                println!("error in booking already booked");
                                let booking_response: BookingResponse = BookingResponse { success: false, message: "Booking Failed, Slots not availaible".to_string(), confirmation_id: 0 };
                                let mut output_stream = vec![RequestType::BOOK as u8];
                                output_stream.push(req_id);
                                booking_response.serialize(&mut output_stream);
                                socket.send_to(&output_stream, addr).unwrap();
                            }
                        }
                    },
                    None => {
                        // return error message if no such facility
                         let booking_response: BookingResponse = BookingResponse { success: false, message: "Booking Failed, Facility not availaible".to_string(), confirmation_id: 0 };
                        let mut output_stream = vec![RequestType::BOOK as u8];
                        output_stream.push(req_id);
                        booking_response.serialize(&mut output_stream);
                        socket.send_to(&output_stream, addr).unwrap();
                        println!("Sent error response for unknown facility");
                    }
                }

            }
            RequestType::UPDATE => {
                // deserialize the update request
                let update_request: Update = Update::deserialize(&buf[..bytes], &mut pos);
                // check for duplicate request using the history hashmap this is At-Most-Once semantics
                if history.contains_key(&(req_id, update_request.confirmation_id)) {
                    println!("duplicate request, and Confirmation id resending previous response");
                    let prev_response = history.get(&(req_id, update_request.confirmation_id)).unwrap();
                    socket.send_to(prev_response, addr).unwrap();
                    continue;
                }
                // Get booking coresponding to the confirmation id
                let booking: Option<&mut Booking> = booking_list.get_mut(&update_request.confirmation_id);
                match booking {
                    Some(booking) => {
                        let facility = all_facilities.get_mut(&booking.facility_name).unwrap();
                        // call the update booking function to update the booking
                        let update_status: bool = facility.update_booking(booking.day, booking.start_slot, booking.num_slots, booking.user_id, update_request.offset);
                        // checck if update was success
                        match update_status {
                            true => {
                                let new_start = booking.start_slot as i8 + update_request.offset;

                                booking.start_slot = new_start as u8;
                                let update_response: UpdateResponse = UpdateResponse { success: true, message: "Booking updated".to_string() };
                                let mut output_stream = vec![RequestType::BOOK as u8];
                                output_stream.push(req_id);
                                update_response.serialize(&mut output_stream);
                                thread::sleep(Duration::from_secs(duration.as_secs()));
                                socket.send_to(&output_stream, addr).unwrap();
                                output_stream = Vec::new();
                                // Send updates to the monitoring clients about the changes in the facility
                                let monitoring_update: MonitoringUpdate = MonitoringUpdate { facility_name: booking.facility_name.clone(), record: facility.clone() };
                                monitoring_update.serialize(&mut output_stream);
                                for addr in &monitoring_clients {
                                    socket.send_to(&output_stream, addr).unwrap();
                                }
                                history.insert((req_id, update_request.confirmation_id), output_stream);

                            },
                            false => {
                                //return error if slots are not available
                                let update_response: UpdateResponse = UpdateResponse { success: false, message: "Update Failed, Slot not availaible".to_string() };
                                let mut output_stream = vec![RequestType::BOOK as u8];
                                output_stream.push(req_id);
                                update_response.serialize(&mut output_stream);
                                socket.send_to(&output_stream, addr).unwrap();
                            }
                        }
                    },
                    None => {
                        // send error if there is no such booking
                        let update_response: UpdateResponse = UpdateResponse { success: false, message: "Update Failed, no such booking made".to_string() };
                        let mut output_stream = vec![RequestType::BOOK as u8];
                        output_stream.push(req_id);
                        update_response.serialize(&mut output_stream);
                        socket.send_to(&output_stream, addr).unwrap();
                    }
                }
            }
            RequestType::MONITOR => {
                let monitor_request: Monitor = Monitor::deserialize(&buf[..bytes], &mut pos);
                // the client sends a request with duration 0 before stopping
                if monitor_request.duration == 0 {
                    if let Some(pos) = monitoring_clients.iter().position(|&x| x == addr) {
                        monitoring_clients.remove(pos);
                    }
                    println!("stopped monitoring {:?}", addr);
                    println!("Clients Monitoring: {:?}", monitoring_clients);
                    continue;           
                }

                // the array to store the list of clients
                monitoring_clients.push(addr);
                println!("Clients Monitoring {:?}", monitoring_clients);
                println!("monitoring {:?} for duration {}", addr, monitor_request.duration);
            }
            RequestType::GetFacilities => {
                let mut output_stream = vec![RequestType::GetFacilities as u8];
                output_stream.push(req_id);
                let facilities: Vec<String> = all_facilities.keys().cloned().collect();
                let mut facility_names: String = format!("");
                for facility in facilities {
                    facility_names = format!("{}  {}",facility_names, facility);
                }
                let facility_bytes = facility_names.as_bytes();
                output_stream.extend_from_slice(facility_bytes);
                thread::sleep(Duration::from_secs(duration.as_secs()));
                socket.send_to(&output_stream, addr).unwrap();
            }
        }
    }

}