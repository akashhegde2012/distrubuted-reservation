## To run server - 
- Open the terminal and run ```cargo run --bin server -- -d 0``` for no delay in server response
- Run ```cargo run --bin server -- -d 10``` for a delay of 10 sec in server response

## To run client - 
- Open the terminal and run ```cargo run --bin client -- --help``` to get the list of commands
- run ```cargo run --bin client -- query --help``` to get list of sub commands for query
- run ```cargo run --bin client -- book --help``` to get args for booking
- run ```cargo run --bin client -- update -h``` to get args for update
- run ```cargo run --bin client -- monitor -h``` for monitoring command