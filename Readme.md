## To run server - 
- Open the terminal and run ```cargo run --bin server -- -d 0``` for no delay in server response
- Run ```cargo run --bin server -- -d 10``` for a delay of 10 sec in server response

## To run client - 
- Open the terminal and run ```cargo run --bin client -- --help``` to get the list of commands
- run ```cargo run --bin client -- query --help``` to get list of sub commands for query
- run ```cargo run --bin client -- book --help``` to get args for booking
- run ```cargo run --bin client -- update -h``` to get args for update
- run ```cargo run --bin client -- monitor -h``` for monitoring command

## Visual Listener (Web Frontend)
- Install dependencies: ```cd visual_listener && python -m venv .venv && source .venv/bin/activate && pip install -r requirements.txt```
- Ensure `tshark` is installed and on your PATH (e.g., via `brew install wireshark --cask` on macOS).
- Start the passive sniffer: ```python -m visual_listener --port 5000```
- macOS loopback example: ```sudo python -m visual_listener --interface lo0 --port 5000```
- Captured UDP frames are printed to the console while the web UI is under construction.
